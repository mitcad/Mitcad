// SPDX-License-Identifier: MIT
#include "LiveServer.hpp"

#include <algorithm>
#include <cstddef>
#include <exception>
#include <stdexcept>
#include <vector>

#include <QApplication>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QDateTime>
#include <QHostAddress>
#include <QJsonArray>
#include <QJsonDocument>
#include <QHash>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QPointer>
#include <QSettings>
#include <QScopedValueRollback>
#include <QStringList>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTimer>
#include <QUuid>

#include "MainWindow.hpp"
#include "agent/AgentContent.hpp"
#include "mcp/LogNames.hpp"
#include "cloud/CloudConsent.hpp"
#include "WindowManager.hpp"
#include "framework/Ribbon.hpp"
#include "framework/TitleBar.hpp"
#include "tutorials/TutorialGuide.hpp"
#include "AgentFolders.hpp"
#include "AgentIndicator.hpp"
#include "AssistantSetup.hpp"
#include "ChatGate.hpp"
#include "EndpointLimits.hpp"
#include "LiveErrors.hpp"
#include "LocalEndpoint.hpp"
#include "LogRing.hpp"
#include "LoopbackListener.hpp"
#include "SocketLifetime.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad::mcp {
namespace {

QString randomId() {
  return QUuid::createUuid().toString(QUuid::Id128);
}

QByteArray protocolError(int code, const QString& message) {
  return QJsonDocument(QJsonObject{{QStringLiteral("jsonrpc"), QStringLiteral("2.0")},
                                  {QStringLiteral("error"), QJsonObject{{QStringLiteral("code"), code},
                                                                      {QStringLiteral("message"), message}}}})
             .toJson(QJsonDocument::Compact) + '\n';
}

} // namespace

struct LiveServer::State {
  struct Client {
    QPointer<QTcpSocket> socket;
    QByteArray input;
    bool authenticated = false;
    // Initialized an MCP session: an agent is connected (mitcad#265).
    bool initialized = false;
    bool initializeAccepted = false;
    QString displayName;
    // clientInfo.version and when the session was initialized (mitcad#710).
    QString version;
    QDateTime since;
    // This connection among the others, to end it alone (mitcad#706).
    QString id = randomId();
    // When it came among the connections (mitcad#935): the oldest one that
    // has not authenticated gives way to a new one.
    quint64 order = 0;
    // Since it came: within kPendingGraceMs it does not give way (mitcad#935).
    QElapsedTimer opened;
    // The chat panel's marker of its own bridge connection (mitcad#947):
    // its calls go through the panel's approvals (ChatGate), and one that
    // waits for the user's answer holds the connection's next requests.
    QString chat;
    QPointer<MainWindow> chatWindow;
    // A window's chat owned the marker when it authenticated: the
    // connection holds none of the clients' slots (mitcad#5208).
    bool ownChat = false;
    QString document;
    bool waiting = false;
    rust::Box<LiveMcpSession> session = new_live_mcp_session();
    // The comments this session was last given (mitcad#1119).
    QByteArray commentsGiven;
    QString commentsDocument;
    // What it may read of the open designs' AI assistant content, as last
    // given (mitcad#5776).
    QByteArray disclosureGiven;
    // The guide step's state this session was last given (mitcad#2012).
    QByteArray guideGiven;
    // The camera resource this session was last given and of which design
    // (mitcad#3224), and the design whose view runs its stream of poses.
    QByteArray cameraGiven;
    QString cameraDocument;
    QPointer<MainWindow> motionWindow;
    // The working context this session was last given (mitcad#4989).
    QByteArray contextGiven;
    // The designs a chat agent made with document_new (mitcad#1266): it
    // may use them beside its own design.
    QList<QPointer<MainWindow>> made;
    // The id of its tools/call that runs now (undefined while none does)
    // and the window it runs in: its notifications/cancelled of that id
    // cancels the window's model job (mitcad#1917).
    QJsonValue running = QJsonValue(QJsonValue::Undefined);
    QPointer<MainWindow> runningIn;
    // When its socket may be deleted (mitcad#5466): not while a call runs
    // inside the socket's readyRead, whose model job waits in a nested
    // event loop that also sees the client close its connection.
    SocketLifetime lifetime;
    // Its bridge's id when that understands kReleasedMethod (mitcad#6605).
    QString bridge;
    // It was let go for a new client: it holds no slot, hears nothing more,
    // and what it still sends is not read; its bridge sends that again on
    // its next connection.
    bool released = false;
    // Since its handshake, or since its last tools/call or resources/read
    // (`used`) ended; `calling` while a tool runs for it.
    QElapsedTimer unused;
    bool used = false;
    bool calling = false;
  };

  // A chat agent's designs: its own and those it made (mitcad#1266).
  static bool chatMayUse(const Client& client, const MainWindow* target) {
    if (target == nullptr) return false;
    if (target == client.chatWindow.data()) return true;
    return std::any_of(client.made.begin(), client.made.end(),
                       [target](const QPointer<MainWindow>& window) { return window.data() == target; });
  }

  LiveServer* owner;
  QPointer<WindowManager> manager;
  QTcpServer listener;
  Endpoint endpoint;
  bool published = false;
  QString unavailable;
  bool handling = false;
  // A request is being refused busy while another call runs (mitcad#2540,
  // refuseCompeting).
  bool refusingBusy = false;
  quint64 connections = 0;
  std::vector<std::shared_ptr<Client>> clients;
  // The assistants let go while idle that have not come back (mitcad#6605):
  // their bridge's id and name, the latest last. They connect again by
  // themselves, so the window gives no advice to reconnect them.
  static constexpr qsizetype kMaxReleasedKept = 64;
  QList<QPair<QString, QString>> releasedAssistants;
  // A refresh of the working contexts is posted (mitcad#4989, giveContexts).
  bool contextsPosted = false;
  struct Comments {
    QByteArray key;
    QByteArray text;
    QString error;
  };
  QHash<QString, Comments> comments;
  bool commentsPosted = false;

  State(LiveServer* object, WindowManager* windows) : owner(object), manager(windows) {}

  MainWindow* window() const { return manager ? manager->activeWindow() : nullptr; }

  MainWindow* documentWindow(const Client& client, const QJsonObject& arguments = {}) const {
    const QString id = arguments.value(QStringLiteral("document")).toString();
    if (!id.isEmpty()) return manager ? manager->windowForDocument(id) : nullptr;
    if (!client.chat.isEmpty()) {
      // Its own design, or the last one it made (mitcad#1266).
      MainWindow* bound = manager ? manager->windowForDocument(client.document) : nullptr;
      return chatMayUse(client, bound) ? bound : nullptr;
    }
    return window();
  }

  ChatGate* chatGate(const Client& client) const {
    return client.chatWindow ? client.chatWindow->chatGate() : nullptr;
  }

  // AI assistant content (mitcad#5776): what every open design may
  // disclose, as its window says now.
  QJsonArray disclosures() const {
    QJsonArray documents;
    if (manager) {
      for (MainWindow* window : manager->windows()) {
        if (window != nullptr && !window->mcpDocumentId().isEmpty()) documents.append(window->agentDisclosure());
      }
    }
    return documents;
  }

  // The design a client's calls and resources go to now.
  MainWindow* targetOf(const Client& client) const {
    return !client.document.isEmpty() && manager ? manager->windowForDocument(client.document)
                                                 : documentWindow(client);
  }

  // A client's session told what it may disclose (mitcad#5776): every open
  // design's approvals and instructions, `target` the design it uses; the
  // notifications of the resources that changed for it written.
  void giveDisclosure(Client& client, MainWindow* target, const QJsonArray& documents) {
    const QJsonObject state{{QStringLiteral("current"), target ? QJsonValue(target->mcpDocumentId()) : QJsonValue()},
                            {QStringLiteral("documents"), documents}};
    const QByteArray text = QJsonDocument(state).toJson(QJsonDocument::Compact);
    if (client.disclosureGiven == text) return;
    try {
      const std::string notes(client.session->set_mcp_disclosure(rust::Str(text.constData(), size_t(text.size()))));
      client.disclosureGiven = text;
      for (const QByteArray& note : QByteArray::fromStdString(notes).split('\n')) {
        if (!note.isEmpty()) write(client, note + '\n');
      }
    } catch (const std::exception& failure) {
      qWarning().noquote() << QStringLiteral("MCP: AI assistant content not given to a client: %1")
                                  .arg(logname::text(QString::fromUtf8(failure.what())));
    }
  }

  // An approval, a revocation or a disabled scope changed: every client
  // hears of it now, not after the next change of a design.
  void giveDisclosures() {
    const QJsonArray documents = disclosures();
    for (const auto& client : clients) {
      if (!client->authenticated || !connected(*client)) continue;
      giveDisclosure(*client, targetOf(*client), documents);
    }
  }

  void refreshComments() {
    bool pending = false;
    // Replaced and closed designs must not retain an unbounded comments cache.
    for (auto i = comments.begin(); i != comments.end();) {
      if (!manager || !manager->windowForDocument(i.key())) i = comments.erase(i);
      else ++i;
    }
    const QJsonArray documents = disclosures();
    for (const auto& client : clients) {
      if (!client->authenticated || !connected(*client)) continue;
      // The working context (mitcad#4989), busy or not: the window's tab and
      // sketch, not the model's.
      giveContext(*client, contextWindow(*client));
      MainWindow* target = targetOf(*client);
      // What it may read of AI assistant content (mitcad#5776), before the
      // comments themselves.
      giveDisclosure(*client, target, documents);
      if (!target) {
        giveComments(*client, client->document, QJsonDocument(QJsonObject{{QStringLiteral("comments"), QJsonArray{}},
            {QStringLiteral("open"), 0}, {QStringLiteral("document"), client->document},
            {QStringLiteral("error"), QStringLiteral("The document has closed or been replaced")}}).toJson(QJsonDocument::Compact));
        continue;
      }
      // The guide step's state (mitcad#2012), busy or not: it is the
      // window's, not the model's.
      giveGuide(*client, target);
      // The camera of the design it now uses (mitcad#3224); within one
      // design the view's frames give it (giveCameras).
      if (client->cameraDocument != target->mcpDocumentId()) giveCamera(*client, target);
      if (target->modelBusy() || target->viewerWidget()->isPainting()) {
        // Never answer a newly selected design with another design's resource.
        if (client->commentsDocument != target->mcpDocumentId()) {
          giveComments(*client, target->mcpDocumentId(), QJsonDocument(QJsonObject{
              {QStringLiteral("document"), target->mcpDocumentId()}, {QStringLiteral("busy"), true},
              {QStringLiteral("retry_after_ms"), 200}}).toJson(QJsonDocument::Compact));
        }
        pending = true;
        continue;
      }
      auto& cached = comments[target->mcpDocumentId()];
      const QByteArray key = QJsonDocument(target->documentSession().snapshot().document).toJson(QJsonDocument::Compact);
      if (key != cached.key) {
        try {
          QJsonObject answer = target->query({{QStringLiteral("query"), QStringLiteral("comments")}}).toObject();
          answer.insert(QStringLiteral("document"), target->mcpDocumentId());
          const QByteArray text = QJsonDocument(answer).toJson(QJsonDocument::Compact);
          if (!cached.text.isEmpty() && cached.text != text)
            qInfo().noquote() << QStringLiteral("MCP: comments changed (%1 open)").arg(answer.value(QStringLiteral("open")).toInt());
          cached.text = text;
          cached.key = key;
          cached.error.clear();
        } catch (const std::exception& failure) {
          const QString error = QString::fromUtf8(failure.what());
          if (error != cached.error) qInfo().noquote() << QStringLiteral("MCP: the comments could not be read: %1")
                                                              .arg(logname::text(error));
          cached.error = error;
        }
      }
      giveComments(*client, target->mcpDocumentId(), cached.text);
    }
    if (pending) scheduleComments(200);
  }

  void giveComments(Client& client, const QString& document, const QByteArray& text) {
    if (text.isEmpty() || client.commentsGiven == text) return;
    try {
      const std::string notification(client.session->set_mcp_comments(rust::Str(text.constData(), size_t(text.size()))));
      client.commentsGiven = text;
      client.commentsDocument = document;
      if (!notification.empty()) write(client, QByteArray::fromStdString(notification) + '\n');
    } catch (const std::exception& failure) {
      qWarning().noquote() << QStringLiteral("MCP: comments not given to a client: %1")
                                  .arg(logname::text(QString::fromUtf8(failure.what())));
    }
  }

  void giveGuide(Client& client, MainWindow* target) {
    QJsonObject state = target->guide()->state();
    state.insert(QStringLiteral("document"), target->mcpDocumentId());
    const QByteArray text = QJsonDocument(state).toJson(QJsonDocument::Compact);
    if (client.guideGiven == text) return;
    try {
      const std::string notification(client.session->set_mcp_guide(rust::Str(text.constData(), size_t(text.size()))));
      client.guideGiven = text;
      if (!notification.empty()) write(client, QByteArray::fromStdString(notification) + '\n');
    } catch (const std::exception& failure) {
      qWarning().noquote() << QStringLiteral("MCP: the guide step not given to a client: %1")
                                  .arg(logname::text(QString::fromUtf8(failure.what())));
    }
  }

  // The camera resource (mitcad#3224): the view's camera as its last frame
  // drew it, scoped to the design the client uses; `own` tells the client
  // whether its own connection moved it, `client` names the connection that
  // did. Given at most once per drawn frame (OcctViewer::cameraChanged).
  void giveCamera(Client& client, MainWindow* target) {
    QJsonObject state = target->mcpCameraResource();
    if (state.contains(QStringLiteral("connection"))) {
      const QString connection = state.take(QStringLiteral("connection")).toString();
      const auto mover = std::find_if(clients.begin(), clients.end(),
                                      [&connection](const auto& other) { return other->id == connection; });
      state.insert(QStringLiteral("own"), connection == client.id);
      state.insert(QStringLiteral("client"), mover != clients.end() ? QJsonValue((*mover)->displayName.left(80))
                                                                    : QJsonValue());
    } else {
      state.insert(QStringLiteral("own"), false);
    }
    const QByteArray text = QJsonDocument(state).toJson(QJsonDocument::Compact);
    if (client.cameraGiven == text) return;
    try {
      const std::string notification(client.session->set_mcp_camera(rust::Str(text.constData(), size_t(text.size()))));
      client.cameraGiven = text;
      client.cameraDocument = target->mcpDocumentId();
      if (!notification.empty()) write(client, QByteArray::fromStdString(notification) + '\n');
    } catch (const std::exception& failure) {
      qWarning().noquote() << QStringLiteral("MCP: the camera not given to a client: %1")
                                  .arg(logname::text(QString::fromUtf8(failure.what())));
    }
  }

  // A frame of `target`'s view drew the camera moved: the clients that use
  // that design hear of it.
  void giveCameras(MainWindow* target) {
    if (!manager) return;
    for (const auto& client : clients) {
      if (!client->authenticated || !connected(*client)) continue;
      MainWindow* used = !client->document.isEmpty() ? manager->windowForDocument(client->document)
                                                     : documentWindow(*client);
      if (used == target) giveCamera(*client, target);
    }
  }

  // The design whose working context a client hears of (mitcad#4989): the
  // one it uses, as for the other resources. When that design was closed or
  // replaced, a client of its own (not the chat's) goes on with the design
  // its next call without a handle goes to, the active one; with none open
  // (or the chat's design gone) there is no design.
  MainWindow* contextWindow(const Client& client) const {
    if (!client.document.isEmpty() && manager) {
      if (MainWindow* bound = manager->windowForDocument(client.document)) return bound;
      if (!client.chat.isEmpty()) return nullptr;
    }
    return documentWindow(client);
  }

  // The working context resource (mitcad#4989): the tab shown and the
  // sketch edited in `target`, or no design without one. Given whenever it
  // differs from what this session was given; the session sends a
  // subscribed client one notification per change.
  void giveContext(Client& client, MainWindow* target) {
    const QJsonObject state =
        target ? target->mcpUiContext()
               : QJsonObject{{QStringLiteral("document"), QJsonValue()}, {QStringLiteral("workspace"), QJsonValue()},
                             {QStringLiteral("tab"), QJsonValue()}, {QStringLiteral("sketch_editing"), false},
                             {QStringLiteral("sketch_kind"), QJsonValue()}};
    const QByteArray text = QJsonDocument(state).toJson(QJsonDocument::Compact);
    if (client.contextGiven == text) return;
    try {
      const std::string notification(client.session->set_mcp_ui_context(rust::Str(text.constData(), size_t(text.size()))));
      client.contextGiven = text;
      if (!notification.empty()) write(client, QByteArray::fromStdString(notification) + '\n');
    } catch (const std::exception& failure) {
      qWarning().noquote() << QStringLiteral("MCP: the working context not given to a client: %1")
                                  .arg(logname::text(QString::fromUtf8(failure.what())));
    }
  }

  // A window's tab or sketch changed: each authenticated client hears of the
  // context of the design it uses, once the change has settled (the tab
  // shown again and the sketch left are one change).
  void giveContexts() {
    contextsPosted = false;
    if (!manager) return;
    for (const auto& client : clients) {
      if (client->authenticated && connected(*client)) giveContext(*client, contextWindow(*client));
    }
  }

  void scheduleContexts() {
    if (contextsPosted || authenticatedClients() == 0) return;
    contextsPosted = true;
    QTimer::singleShot(0, owner, [this] { giveContexts(); });
  }

  // A client's stream of poses ends where it runs (mitcad#3224): it
  // disconnected, or went on in another design.
  static void endMotion(Client& client, const QString& why) {
    if (client.motionWindow) client.motionWindow->viewerWidget()->endCameraMotionOf(client.id, why);
    client.motionWindow.clear();
  }

  void scheduleComments(int delay) {
    if (commentsPosted || !manager || authenticatedClients() == 0) return;
    commentsPosted = true;
    QTimer::singleShot(delay, owner, [this] { commentsPosted = false; refreshComments(); });
  }

  void attachWindow(MainWindow* target) {
    target->installEventFilter(owner);
    QObject::connect(target, &QWidget::windowTitleChanged, owner, [this] { publishWindow(); });
    QObject::connect(&target->documentSession(), &DocumentSession::changed, owner, [this] { scheduleComments(0); });
    // The guide step's events (mitcad#2012) go out as its resource changes.
    QObject::connect(target->guide(), &TutorialGuide::changed, owner, [this] { scheduleComments(0); });
    // The camera resource follows the view's frames (mitcad#3224).
    const QPointer<MainWindow> watched(target);
    QObject::connect(target->viewerWidget(), &OcctViewer::cameraChanged, owner, [this, watched] {
      if (watched) giveCameras(watched.data());
    }, Qt::QueuedConnection);
    // The working context follows the toolbar's tab, its Sketch tab and a
    // drawing's tab (mitcad#4989).
    if (Ribbon* ribbon = target->ribbon()) {
      QObject::connect(ribbon, &Ribbon::tabChanged, owner, [this] { scheduleContexts(); });
      QObject::connect(ribbon, &Ribbon::sketchModeChanged, owner, [this] { scheduleContexts(); });
      QObject::connect(ribbon, &Ribbon::drawingModeChanged, owner, [this] { scheduleContexts(); });
    }
    if (published) target->setMcpListener(endpoint.instance, endpoint.port);
    else if (!unavailable.isEmpty()) target->setMcpUnavailable(unavailable);
  }

  void failed(const QString& reason) {
    // Shown in the agent indicator's menu: main()'s text of the same failure.
    unavailable = QCoreApplication::translate("main", "The listener for assistants did not start: %1").arg(reason);
    if (manager) for (MainWindow* target : manager->windows()) target->setMcpUnavailable(unavailable);
  }

  void publishWindow() {
    if (!published || !window()) return;
    // The design's name as the title bar shows it (mitcad#1149): not the
    // raw title, whose "[*]" is Qt's placeholder of the modified mark.
    endpoint.title = TitleBar::documentTitleOf(window()->windowTitle());
    QString error;
    if (!publishWindowState(endpoint, &error)) qWarning().noquote() << logname::text(error);
  }

  void activated() {
    endpoint.activatedAt = QDateTime::currentMSecsSinceEpoch();
    publishWindow();
  }

  // The window shows whether agents are connected and can disconnect them
  // (mitcad#265), all or some (mitcad#706).
  void updateAgents() {
    QList<ConnectedAgent> agents;
    for (const auto& client : clients) {
      // The chat panel's own agent is the chat's, not a connected
      // assistant to disconnect while the chat uses it (mitcad#1289); the
      // indicator says when it works.
      if (client->initialized && client->chat.isEmpty() && connected(*client)) {
        agents.append({client->displayName, client->version, client->since, client->id, !client->chat.isEmpty()});
      }
    }
    endpoint.agents.clear();
    for (const ConnectedAgent& agent : agents) {
      if (!endpoint.agents.contains(agent.name)) endpoint.agents.append(agent.name.left(256));
    }
    publishWindow();
    QStringList released;
    for (const auto& [bridge, name] : releasedAssistants) {
      if (!released.contains(name)) released << name;
    }
    if (manager) for (MainWindow* target : manager->windows()) {
      target->setMcpReleased(released);
      QList<ConnectedAgent> shown;
      for (const auto& agent : agents) {
        const auto found = std::find_if(clients.begin(), clients.end(), [&](const auto& client) { return client->id == agent.id; });
        if (found != clients.end() && ((*found)->chat.isEmpty() || (*found)->chatWindow == target)) shown.append(agent);
      }
      target->setMcpAgents(shown, [this](const QStringList& ids) { disconnectClients(ids); });
    }
  }

  // The user's Disconnect (or a row unchecked in the assistant menu): these
  // clients end, and their rows' new clients are refused until the row is
  // checked again or Connect allows the assistant (mitcad#1289, mitcad#1299).
  void disconnectClients(const QStringList& ids) {
    QStringList labels;
    for (const auto& client : clients) {
      if (client->initialized && client->socket && ids.contains(client->id)) {
        if (client->chat.isEmpty() && !labels.contains(client->displayName)) labels << client->displayName;
        client->socket->abort();
      }
    }
    if (!labels.isEmpty()) {
      blockAssistants(labels);
      qInfo().noquote() << QStringLiteral("MCP: %1 disconnected until allowed again").arg(labels.join(QStringLiteral(", ")));
    }
    updateAgents();
  }

  // An initialize of a blocked assistant: refused with why and how to allow
  // it, and the connection closed. The blocks are in the settings: they hold
  // after a restart (mitcad#1299).
  bool refusedAsDisconnected(Client& client, const QByteArray& message) {
    if (!client.chat.isEmpty() || client.initializeAccepted) return false;
    const QJsonObject request = QJsonDocument::fromJson(message).object();
    if (request.value(QStringLiteral("method")).toString() != QStringLiteral("initialize") ||
        !request.contains(QStringLiteral("id"))) {
      return false;
    }
    const QString label = request.value(QStringLiteral("params")).toObject().value(QStringLiteral("clientInfo"))
        .toObject().value(QStringLiteral("name")).toString().simplified().left(80);
    const QString reason = assistantRefusal(label);
    if (reason.isEmpty()) return false;
    write(client, QJsonDocument(QJsonObject{{QStringLiteral("jsonrpc"), QStringLiteral("2.0")},
                                            {QStringLiteral("id"), request.value(QStringLiteral("id"))},
                                            {QStringLiteral("error"), QJsonObject{{QStringLiteral("code"), -32001},
                                                                                 {QStringLiteral("message"), reason}}}})
                          .toJson(QJsonDocument::Compact) + '\n');
    qInfo().noquote() << QStringLiteral("MCP refused: %1 is blocked in the assistant menu").arg(label.left(80));
    if (client.socket) client.socket->disconnectFromHost();
    return true;
  }

  void write(Client& client, const QByteArray& response) {
    if (client.socket && client.socket->state() == QAbstractSocket::ConnectedState) {
      // The Rust dispatcher bounds each response to kMaxFrameBytes.
      // This separate queue budget protects against a client that stops reading.
      if (client.socket->bytesToWrite() + response.size() > 4 * (kMaxFrameBytes + 1)) {
        client.socket->abort();
      } else {
        client.socket->write(response);
        // Sent now, not at the event loop's next pass: a call that starts
        // a frame (ui_navigate's motion) would otherwise hold its reply
        // until that frame is drawn, and a frame slower than ui_navigate's
        // 100 ms timeout ended the motion before the client's next call
        // could come (mitcad#4717).
        client.socket->flush();
      }
    }
  }

  // One let go (mitcad#6605) is no longer connected, though its socket stays
  // open until its bridge has read that.
  static bool connected(const Client& client) {
    return !client.released && client.socket && client.socket->state() == QAbstractSocket::ConnectedState;
  }

  int authenticatedClients() const {
    return static_cast<int>(std::count_if(clients.begin(), clients.end(), [](const auto& client) {
      return client->authenticated && connected(*client);
    }));
  }

  // The connections that hold the clients' slots: the chat panel's own
  // bridges do not (mitcad#5208).
  int slotClients() const {
    return static_cast<int>(std::count_if(clients.begin(), clients.end(),
                                          [](const auto& client) { return holdsSlot(*client); }));
  }

  static bool holdsSlot(const Client& client) {
    return client.authenticated && !client.ownChat && connected(client);
  }

  // A tools/call or resources/read of the client came, or its call ended.
  static void noteUse(Client& client) {
    client.used = true;
    client.unused.start();
  }

  static SlotUse slotUse(const Client& client) {
    SlotUse use;
    use.canBeTold = !client.bridge.isEmpty();
    use.ready = client.initialized;
    use.ownChat = client.ownChat;
    use.running = client.calling || !client.running.isUndefined() || client.lifetime.dispatching() > 0;
    use.waiting = client.waiting;
    use.unread = !client.input.isEmpty() || (client.socket && client.socket->bytesAvailable() > 0);
    if (client.motionWindow) {
      const OcctViewer* view = client.motionWindow->viewerWidget();
      use.moving = view->cameraMotionActive() && view->cameraMotionConnection() == client.id;
    }
    use.used = client.used;
    use.idleMs = client.unused.isValid() ? client.unused.elapsed() : 0;
    return use;
  }

  // The idle client that gives way when no slot is free (mitcad#6605), or
  // none. What the clients have sent is taken from the system first: one
  // whose call has just come is not idle, and one found closed holds no slot
  // any more (the caller counts them again).
  std::shared_ptr<Client> idleClient() const {
    const std::vector<std::shared_ptr<Client>> known = clients;
    std::vector<std::shared_ptr<Client>> held;
    std::vector<SlotUse> uses;
    for (const auto& client : known) {
      if (!holdsSlot(*client)) continue;
      if (clientToRelease({slotUse(*client)}) == 0) client->socket->waitForReadyRead(0);
      if (!holdsSlot(*client)) continue;
      held.push_back(client);
      uses.push_back(slotUse(*client));
    }
    const int index = clientToRelease(uses);
    return index < 0 ? nullptr : held[static_cast<std::size_t>(index)];
  }

  // Lets an idle client go so that a new one gets its slot (mitcad#6605).
  // Its bridge is told, with the tools this window lists, and closes the
  // connection; what it sent meanwhile it sends again when it connects for
  // its client's next call. The listener does not close first: the system
  // could then drop the message before the bridge reads it. This blocks
  // nothing: the assistant may connect again at once.
  void release(Client& client) {
    write(client, QJsonDocument(QJsonObject{
                      {QStringLiteral("jsonrpc"), QStringLiteral("2.0")},
                      {QStringLiteral("method"), QLatin1String(kReleasedMethod)},
                      {QStringLiteral("params"), QJsonObject{{QStringLiteral("input_tools"), inputToolsAllowed(client)},
                                                             {QStringLiteral("cloud_tools"), cloudAvailable()}}}})
                          .toJson(QJsonDocument::Compact) + '\n');
    client.released = true;
    client.input.clear();
    if (client.chat.isEmpty()) {
      releasedAssistants.append(QPair<QString, QString>(client.bridge, client.displayName));
      if (releasedAssistants.size() > kMaxReleasedKept) releasedAssistants.removeFirst();
    }
    qInfo().noquote() << QStringLiteral("MCP: %1 was idle and gave its place to a new client").arg(client.displayName);
    if (client.socket) {
      QTimer::singleShot(kReleaseCloseMs, client.socket.data(), [socket = client.socket.data()] { socket->abort(); });
    }
    QTimer::singleShot(0, owner, [this] { updateAgents(); });
  }

  // Clicks, keys and dialogs for viewing (mitcad#1735): only in a run
  // started with --mcp-folder, and never for the chat's own connection.
  static bool inputToolsAllowed(const Client& client) { return runAgentFoldersGiven() && client.chat.isEmpty(); }

  // A tool's result back to the client, through the session's pending
  // request.
  void finishTool(Client& client, const QJsonObject& value, bool error) {
    noteUse(client);
    // The approvals as they are now (mitcad#5776): an answer asked before a
    // revocation is checked against it when it is delivered.
    giveDisclosure(client, targetOf(client), disclosures());
    try {
      const QByteArray result = QJsonDocument(value).toJson(QJsonDocument::Compact);
      const std::string response(client.session->finish_mcp(rust::Str(result.constData(), size_t(result.size())), error));
      write(client, QByteArray::fromStdString(response) + '\n');
    } catch (const std::exception& failure) {
      write(client, protocolError(-32603, QString::fromUtf8(failure.what())));
    }
  }

  void runTool(Client& client, const QString& tool, const QJsonObject& arguments) {
    // Not idle while it runs, however long (mitcad#6605).
    const QScopedValueRollback<bool> calling(client.calling, true);
    QJsonObject value;
    bool error = false;
    // The chat's own calls (mitcad#947): it tells its changes of the
    // design from the user's.
    const QString chat = client.chat;
    if (ChatGate* gate = chat.isEmpty() ? nullptr : chatGate(client)) {
      gate->toolStarted(chat, tool);
    }
    try {
      const QPointer<MainWindow> target(documentWindow(client, arguments));
      if (!target) {
        // A handle of a replaced or closed design names no window: the
        // client lists the open designs again, as with one window.
        if (!arguments.value(QStringLiteral("document")).toString().isEmpty())
          throw std::runtime_error(
              "No open document with this handle (unknown, closed or replaced); call document_list after New or Open");
        throw std::runtime_error("The application document window has closed");
      }
      // The live catalog (mitcad#265): MainWindowMcp.cpp, MainWindowMcpUi.cpp.
      // An applied model command is an error only when a feature it
      // added or edited fails; finish_mcp decides (mitcad#401).
      if (!client.chat.isEmpty() && !chatMayUse(client, target.data()))
        throw std::runtime_error("A chat agent can only access its own document and the documents it made");
      const QString document = target->mcpDocumentId();
      client.runningIn = target;
      // A stream of poses goes on in one design (mitcad#3224): a call in
      // another one ends it where it ran.
      if (tool == QLatin1String("ui_camera") && client.motionWindow && client.motionWindow != target)
        endMotion(client, QStringLiteral("its client went on in another design"));
      // The calling connection: ui_camera's poses and the camera resource
      // name it (mitcad#3224).
      target->setMcpCaller(client.id);
      try {
        value = target->mcpTool(tool, arguments);
      } catch (...) {
        if (target) target->setMcpCaller(QString());
        throw;
      }
      if (!target) {
        client.document = document;
        throw std::runtime_error("The application document window closed during the request");
      }
      target->setMcpCaller(QString());
      if (tool == QLatin1String("ui_camera")) {
        const OcctViewer* view = target->viewerWidget();
        client.motionWindow = view->cameraMotionActive() && view->cameraMotionConnection() == client.id
                                  ? target : QPointer<MainWindow>();
      }
      if (tool == QLatin1String("document_new")) {
        // The agent goes on in the design it made (mitcad#1266): an omitted
        // handle goes there; the design it came from keeps its handle.
        const QString made = value.value(QStringLiteral("document")).toString();
        if (MainWindow* created = manager ? manager->windowForDocument(made) : nullptr) {
          client.document = made;
          if (!client.chat.isEmpty()) client.made.append(created);
        }
      } else if (client.chat.isEmpty() || document == client.document) {
        // A chat agent's binding moves only with the design it is bound to
        // (document_open replaces it), not with a read of another one.
        client.document = target->mcpDocumentId();
      }
      scheduleComments(0);
    } catch (const Refusal& refusal) {
      // Busy (when to retry), a panel's state.
      error = true;
      value = refusal.fields();
      value.insert(QStringLiteral("error"), QString::fromUtf8(refusal.what()));
    } catch (const std::exception& failure) {
      error = true;
      value = {{QStringLiteral("error"), QString::fromUtf8(failure.what())}};
    }
    if (ChatGate* gate = chat.isEmpty() ? nullptr : chatGate(client)) {
      gate->toolFinished(chat, tool, error);
    }
    client.running = QJsonValue(QJsonValue::Undefined);
    client.runningIn.clear();
    finishTool(client, value, error);
  }

  // The client's notifications/cancelled of its tools/call that runs now
  // (mitcad#1917), read while that call's model job computes, when the
  // client's other messages wait for the call to end: the window's model
  // job is cancelled, as the progress dialog's Cancel does (a kernel call
  // that does not return is given up), and the call answers with its
  // error, "the computation was canceled". Its other lines stay for later.
  void takeCancellation(Client& client) {
    if (!client.socket || client.running.isUndefined()) {
      return;
    }
    // (Read here: the socket's readyRead is not emitted while the call runs
    // inside it.)
    if (client.input.size() <= kMaxFrameBytes &&
        (client.socket->bytesAvailable() > 0 || client.socket->waitForReadyRead(0))) {
      client.input += client.socket->read(kMaxFrameBytes + 1 - client.input.size());
    }
    qsizetype from = 0;
    for (qsizetype newline = client.input.indexOf('\n'); newline >= 0;
         newline = client.input.indexOf('\n', from)) {
      const QJsonObject message = QJsonDocument::fromJson(client.input.mid(from, newline - from)).object();
      if (message.value(QStringLiteral("method")).toString() != QStringLiteral("notifications/cancelled") ||
          message.contains(QStringLiteral("id")) ||
          message.value(QStringLiteral("params")).toObject().value(QStringLiteral("requestId")) != client.running) {
        from = newline + 1;
        continue;
      }
      client.input.remove(from, newline + 1 - from);
      qInfo().noquote() << QStringLiteral("MCP: %1 cancelled its running call")
                               .arg(client.displayName.isEmpty() ? QStringLiteral("a client") : client.displayName);
      if (client.runningIn) {
        client.runningIn->cancelModelJob();
      }
    }
  }

  // The user answered a chat call's card: run it or refuse it, then the
  // connection's next requests.
  void resume(const std::weak_ptr<Client>& weak, const QString& tool, const QJsonObject& arguments, bool allowed,
              const QString& reason) {
    const std::shared_ptr<Client> client = weak.lock();
    if (!client || !client->waiting || !connected(*client)) {
      return;
    }
    if (handling) {
      // Another client's model command runs Qt's progress loop: after it.
      QTimer::singleShot(20, owner, [this, weak, tool, arguments, allowed, reason] {
        resume(weak, tool, arguments, allowed, reason);
      });
      return;
    }
    client->waiting = false;
    handling = true;
    if (allowed) {
      runTool(*client, tool, arguments);
    } else {
      finishTool(*client,
                 {{QStringLiteral("error"), reason.isEmpty() ? QStringLiteral("The user did not allow this.") : reason},
                  {QStringLiteral("denied"), true}},
                 true);
    }
    handling = false;
    drain(client);
  }

  void frame(const std::shared_ptr<Client>& shared, const QByteArray& message) {
    Client& client = *shared;
    if (!client.authenticated) {
      const AuthLine line = parseAuthLine(message);
      // The chat panel's own connection carries its marker beside the token
      // (mitcad#947).
      const QString& marker = line.chat;
      const bool chatMarked = !marker.isEmpty();
      // The token in constant time; only authenticated connections hold
      // the clients' slots (mitcad#935).
      bool accepted = line.valid && sameToken(line.token, endpoint.token);
      if (accepted && line.probe) {
        // A probe (mitcad#6605) hears whether all slots are taken and
        // whether a client would get in now; it takes no slot, lets no
        // client go, and its connection ends here.
        const bool room = clientSlotFree(slotClients()) || idleClient() != nullptr;
        const bool taken = !clientSlotFree(slotClients());
        write(client, QJsonDocument(QJsonObject{{QStringLiteral("authenticated"), true},
                                                {QStringLiteral("full"), taken},
                                                {QStringLiteral("room"), room || !taken}})
                              .toJson(QJsonDocument::Compact) + '\n');
        if (client.socket) client.socket->disconnectFromHost();
        return;
      }
      // The window whose chat owns the marker: its own bridge always gets
      // in (mitcad#5208), so that assistants connected from elsewhere
      // cannot keep the chat panel from its tools.
      MainWindow* chatOwner = nullptr;
      if (accepted && chatMarked && manager) {
        for (MainWindow* target : manager->windows()) {
          if (target->chatGate() && target->chatGate()->ownsMarker(marker)) { chatOwner = target; break; }
        }
      }
      // All slots taken: the client idle the longest gives way (mitcad#6605).
      if (accepted && !clientAdmitted(slotClients(), chatOwner != nullptr)) {
        const std::shared_ptr<Client> idle = idleClient();
        if (idle && !clientAdmitted(slotClients(), false)) release(*idle);
      }
      const bool full = accepted && !clientAdmitted(slotClients(), chatOwner != nullptr);
      accepted = accepted && !full;
      write(client, accepted ? QByteArray("{\"authenticated\":true}\n")
                    : full   ? QByteArray("{\"authenticated\":false,\"error\":\"") + kTooManyClients + "\"}\n"
                             : QByteArray("{\"authenticated\":false}\n"));
      client.authenticated = accepted;
      if (accepted) client.bridge = line.bridge;
      if (accepted && chatMarked) {
        client.chat = marker;
        if (chatOwner != nullptr) {
          client.chatWindow = chatOwner;
          client.document = chatOwner->mcpDocumentId();
          client.ownChat = true;
        }
      }
      if (!accepted && client.socket) {
        client.socket->disconnectFromHost();
      }
      return;
    }
    if (QString::fromUtf8(message).toUtf8() != message) {
      write(client, protocolError(-32700, QStringLiteral("Invalid UTF-8 JSON message")));
      return;
    }
    // An assistant the user disconnected (mitcad#1289).
    if (refusedAsDisconnected(client, message)) {
      return;
    }
    // Comments for agents (mitcad#1119): whether agents may resolve them
    // (Preferences › AI Assistants), and the design's comments as they are
    // now, before the request reads them.
    client.session->set_mcp_comment_policy(
        QSettings().value(QStringLiteral("ai/agentsMayResolveComments"), false).toBool());
    // Whether agents may use the print libraries (mitcad#2224): off, their
    // calls are refused in words naming the preference.
    client.session->set_mcp_print_library_policy(agentsMayUsePrintLibraries());
    client.session->set_mcp_input_tools(inputToolsAllowed(client));
    // MitCad Cloud hidden (mitcad#3221, mitcad#2988): its tools
    // (cloud_publish_suggest) are neither listed nor accepted.
    client.session->set_mcp_cloud_tools(cloudAvailable());
    // (Not for a request refused busy while another call runs, mitcad#2540:
    // nothing else is read then.)
    if (!refusingBusy) {
      refreshComments();
    }
    const auto request = QJsonDocument::fromJson(message).object();
    if (const QString method = request.value(QStringLiteral("method")).toString();
        method == QStringLiteral("tools/call") || method == QStringLiteral("resources/read")) {
      noteUse(client);
    }
    try {
      const std::string planText(client.session->prepare_mcp(rust::Str(message.constData(), size_t(message.size()))));
      const auto plan = QJsonDocument::fromJson(QByteArray::fromStdString(planText)).object();
      if (plan.contains(QStringLiteral("response"))) {
        const auto response = plan.value(QStringLiteral("response"));
        if (!response.isNull()) {
          // The Rust dispatcher serializes IDs losslessly, including u64.
          write(client, response.toString().toUtf8() + '\n');
          if (!client.initializeAccepted &&
              request.value(QStringLiteral("method")).toString() ==
                  QStringLiteral("initialize") &&
              QJsonDocument::fromJson(response.toString().toUtf8()).object().contains(QStringLiteral("result"))) {
            client.initializeAccepted = true;
            const QJsonObject info = request.value(QStringLiteral("params")).toObject()
                .value(QStringLiteral("clientInfo")).toObject();
            const auto label = [](QString text, qsizetype length) {
              for (QChar& character : text) if (!character.isPrint()) character = QLatin1Char(' ');
              return text.simplified().left(length);
            };
            client.displayName = label(info.value(QStringLiteral("name")).toString(), 80);
            client.version = label(info.value(QStringLiteral("version")).toString(), 40);
            if (client.displayName.isEmpty()) client.displayName = QObject::tr("Unnamed client");
          }
        } else if (!client.initialized && client.initializeAccepted &&
                   request.value(QStringLiteral("jsonrpc")).toString() == QStringLiteral("2.0") &&
                   !request.contains(QStringLiteral("id")) &&
                   (!request.contains(QStringLiteral("params")) || request.value(QStringLiteral("params")).isObject()) &&
                   request.value(QStringLiteral("method")).toString() == QStringLiteral("notifications/initialized")) {
          client.initialized = true;
          client.since = QDateTime::currentDateTime();
          client.unused.start();
          // Let go before, it is back (mitcad#6605).
          releasedAssistants.removeIf([&client](const QPair<QString, QString>& released) {
            return !client.bridge.isEmpty() && released.first == client.bridge;
          });
          // A known assistant that connected stays in the assistant menu
          // after a restart (mitcad#1299); the chat's own agent is not one.
          if (client.chat.isEmpty()) rememberAssistantRows({assistantRowKey(client.displayName)});
          updateAgents();
        }
        return;
      }
      const QString tool = plan.value(QStringLiteral("tool")).toString();
      auto arguments = plan.value(QStringLiteral("arguments")).toObject();
      // Bind an omitted handle before a user approval can change the active window.
      if (!arguments.contains(QStringLiteral("document"))) {
        if (MainWindow* target = documentWindow(client)) arguments.insert(QStringLiteral("document"), target->mcpDocumentId());
      }
      if (refusingBusy) {
        // A model request to a design that computes for another call
        // (mitcad#2540, competingCall): its window refuses it at once as
        // busy, with when to retry, before anything runs.
        runTool(client, tool, arguments);
        return;
      }
      if (!client.chat.isEmpty()) {
        // The chat's own connection (mitcad#947): its approvals first.
        ChatGate* gate = chatGate(client);
        if (gate == nullptr) {
          finishTool(client, {{QStringLiteral("error"), QStringLiteral("The chat that started this agent has closed.")}},
                     true);
          return;
        }
        const std::weak_ptr<Client> weak = shared;
        const QPointer<QObject> server(owner);
        const ChatGate::Decision decision = gate->decide(
            client.chat, tool, arguments, [this, server, weak, tool, arguments](bool allowed, const QString& reason) {
              if (server) {
                QTimer::singleShot(0, server.data(), [this, weak, tool, arguments, allowed, reason] {
                  resume(weak, tool, arguments, allowed, reason);
                });
              }
            });
        if (decision.verdict == ChatGate::Verdict::Deny) {
          finishTool(client, {{QStringLiteral("error"), decision.reason}, {QStringLiteral("denied"), true}}, true);
          return;
        }
        if (decision.verdict == ChatGate::Verdict::Ask) {
          client.waiting = true;
          return;
        }
      }
      client.running = request.value(QStringLiteral("id"));
      // Its cancellation is looked for while it runs (mitcad#1917): the
      // call runs inside this socket's readyRead, which Qt does not emit
      // again meanwhile.
      QTimer cancellations;
      cancellations.setInterval(20);
      QObject::connect(&cancellations, &QTimer::timeout, owner, [this, weak = std::weak_ptr<Client>(shared)] {
        if (const std::shared_ptr<Client> alive = weak.lock()) {
          takeCancellation(*alive);
        }
      });
      cancellations.start();
      runTool(client, tool, arguments);
    } catch (const std::exception& failure) {
      write(client, protocolError(-32603, QString::fromUtf8(failure.what())));
    }
  }

  // The next line of a client while another call runs (mitcad#2540): true
  // for a model request (model_query, model_command) to a design whose
  // model computes, the other call's job or another one. Read from the
  // socket when no whole line is waiting. A client whose own call runs
  // keeps its lines for that call's cancellation (takeCancellation).
  bool competingCall(Client& client) {
    if (!connected(client) || !client.initialized || client.waiting || !client.running.isUndefined()) {
      return false;
    }
    if (!client.input.contains('\n') && client.input.size() <= kMaxFrameBytes &&
        client.socket->bytesAvailable() > 0) {
      client.input += client.socket->read(kMaxFrameBytes + 1 - client.input.size());
    }
    const qsizetype newline = client.input.indexOf('\n');
    if (newline < 0 || newline > kMaxFrameBytes) {
      return false;
    }
    const QJsonObject request = QJsonDocument::fromJson(client.input.left(newline)).object();
    if (request.value(QStringLiteral("method")).toString() != QStringLiteral("tools/call") ||
        !request.contains(QStringLiteral("id"))) {
      return false;
    }
    const QJsonObject params = request.value(QStringLiteral("params")).toObject();
    const QString tool = params.value(QStringLiteral("name")).toString();
    if (tool != QStringLiteral("model_query") && tool != QStringLiteral("model_command")) {
      return false;
    }
    const MainWindow* target = documentWindow(client, params.value(QStringLiteral("arguments")).toObject());
    return target != nullptr && target->modelBusy();
  }

  // While a call runs (a model job's progress loop: a long analysis query,
  // a recompute), another client's model requests to a design that
  // computes are answered at once as busy with when to retry, as the
  // window answers them (mitcad#2540): they do not wait minutes for the
  // call to end. Its other requests, and those after them, wait for the
  // call to end as before (drain runs again then).
  void refuseCompeting(const std::shared_ptr<Client>& client) {
    for (int refused = 0; refused < 32 && competingCall(*client); ++refused) {
      const qsizetype newline = client->input.indexOf('\n');
      const QByteArray message = client->input.left(newline);
      client->input.remove(0, newline + 1);
      const QScopedValueRollback<bool> refusing(refusingBusy, true);
      frame(client, message);
    }
  }

  void drain(const std::shared_ptr<Client>& client) {
    if (client->released) {
      // Never run here (mitcad#6605): its bridge sends it again.
      if (client->socket) client->socket->readAll();
      return;
    }
    if (!client->socket || client->socket->state() != QAbstractSocket::ConnectedState || client->waiting) {
      return;
    }
    if (handling && client->authenticated) {
      refuseCompeting(client);
      return;
    }
    const bool alreadyHandling = handling;
    handling = true;
    int processed = 0;
    while (processed < 32 && client->socket && client->socket->state() == QAbstractSocket::ConnectedState) {
      // Discovery can authenticate a new connection while another model
      // command's progress loop runs. Its tools wait until that call ends.
      if (alreadyHandling && client->authenticated) {
        break;
      }
      const qsizetype limit = client->authenticated ? kMaxFrameBytes : 4096;
      const qsizetype newline = client->input.indexOf('\n');
      if (newline >= 0) {
        if (newline > limit) {
          write(*client, protocolError(-32600, QStringLiteral("Message exceeds the input limit")));
          client->socket->disconnectFromHost();
          break;
        }
        QByteArray message = client->input.left(newline);
        client->input.remove(0, newline + 1);
        frame(client, message);
        ++processed;
        if (client->waiting) {
          break; // the user's answer comes first (mitcad#947)
        }
        continue;
      }
      if (client->input.size() > limit) {
        write(*client, protocolError(-32600, QStringLiteral("Message exceeds the input limit")));
        client->socket->disconnectFromHost();
        break;
      }
      if (!client->socket->bytesAvailable()) {
        break;
      }
      client->input += client->socket->read(limit + 1 - client->input.size());
    }
    handling = alreadyHandling;
    if (alreadyHandling) {
      return;
    }
    // Model commands run Qt's progress loop. Other clients' readyRead
    // callbacks can arrive inside it; consume them only once it finishes.
    QTimer::singleShot(0, owner, [this] {
      const auto waiting = clients;
      for (const auto& other : waiting) {
        if (other->socket && (other->socket->bytesAvailable() || other->input.contains('\n') ||
                              other->input.size() > (other->authenticated ? kMaxFrameBytes : 4096))) {
          drain(other);
        }
      }
    });
  }

  void accept() {
    while (listener.hasPendingConnections()) {
      auto* socket = listener.nextPendingConnection();
      clients.erase(std::remove_if(clients.begin(), clients.end(), [](const auto& client) { return !client->socket; }),
                    clients.end());
      // Connections that have not authenticated hold no client slot; when
      // kMaxPending of them wait, the oldest gives way (mitcad#935): idle
      // connections of another local account cannot keep agents out. The
      // lines already written are read first: a burst of new connections
      // closes only connections that have not authenticated by then, not an
      // agent's whose line was still unread.
      const std::vector<std::shared_ptr<Client>> known = clients;
      for (const auto& waiting : known) {
        if (!waiting->authenticated && connected(*waiting) &&
            (waiting->socket->bytesAvailable() > 0 || waiting->socket->waitForReadyRead(0))) {
          drain(waiting);
        }
      }
      std::vector<std::shared_ptr<Client>> pending;
      std::vector<quint64> since;
      std::vector<qint64> waited;
      for (const auto& client : clients) {
        if (!client->authenticated && connected(*client)) {
          pending.push_back(client);
          since.push_back(client->order);
          waited.push_back(client->opened.elapsed());
        }
      }
      // A connection just come has its grace to send its line: idle ones
      // opened again as soon as they close must not close an agent's first.
      const int oldest = pendingToClose(since, waited);
      if (oldest >= 0) {
        pending[static_cast<std::size_t>(oldest)]->socket->abort();
      }
      socket->setParent(owner);
      socket->setReadBufferSize(kMaxFrameBytes + 1);
      auto client = std::make_shared<Client>();
      client->socket = socket;
      client->order = ++connections;
      client->opened.start();
      clients.push_back(client);
      QObject::connect(socket, &QTcpSocket::readyRead, owner, [this, client] {
        // The calls run inside this emission (mitcad#5466): a disconnect
        // in a call's nested event loop deletes the socket only after it.
        const SocketLifetime::Dispatch dispatch(client->lifetime, client->socket.data());
        drain(client);
      });
      const std::weak_ptr<Client> weak = client;
      QObject::connect(socket, &QTcpSocket::disconnected, owner, [this, socket, weak] {
        // Deleted later at once between calls, or once the call that runs
        // in the socket's readyRead has returned (mitcad#5466). Its call's
        // result is then dropped: write() sends nothing to a closed socket.
        if (const std::shared_ptr<Client> gone = weak.lock()) gone->lifetime.end(socket);
        else socket->deleteLater();
        // Its stream of poses ends with it (mitcad#3224).
        if (const std::shared_ptr<Client> gone = weak.lock()) endMotion(*gone, QStringLiteral("its client disconnected"));
        // The chat's agent ended (mitcad#947): its card goes.
        if (const std::shared_ptr<Client> gone = weak.lock(); gone && !gone->chat.isEmpty()) {
          gone->waiting = false;
          if (ChatGate* gate = chatGate(*gone)) {
            gate->connectionClosed(gone->chat);
          }
        }
        // Once the socket's QPointer has cleared. A connection that never
        // initialized was never among the agents: its end changes nothing
        // the window shows, and the idle connections that other local
        // accounts may open and reopen (mitcad#935) must not rewrite the
        // window's record and its agent indicator each time, which kept the
        // event loop too busy to read an agent's authentication.
        const std::shared_ptr<Client> ended = weak.lock();
        if (!ended || ended->initialized) {
          QTimer::singleShot(0, owner, [this] { updateAgents(); });
        }
      });
      QTimer::singleShot(5000, socket, [client] {
        if (!client->authenticated && client->socket) {
          client->socket->abort();
        }
      });
    }
  }
};

LiveServer::LiveServer(WindowManager* manager, QObject* parent)
    : QObject(parent), m_state(std::make_unique<State>(this, manager)) {
  for (MainWindow* window : manager->windows()) m_state->attachWindow(window);
  connect(manager, &WindowManager::windowAdded, this, [this](MainWindow* window) {
    m_state->attachWindow(window);
    m_state->updateAgents();
  });
  connect(manager, &WindowManager::windowsChanged, this, [this] { m_state->scheduleComments(0); m_state->updateAgents(); });
  // The user approved, revoked or disabled AI assistant content
  // (mitcad#5776): every connection hears of it at once.
  connect(&agent::AgentContent::instance(), &agent::AgentContent::changed, this,
          [this] { m_state->giveDisclosures(); });
  connect(manager, &WindowManager::activeWindowChanged, this, [this] {
    // Unbound external clients follow focus; chat clients remain document-bound.
    for (const auto& client : m_state->clients) if (client->chat.isEmpty()) client->document.clear();
    // Their streams of poses end in a design no longer active (mitcad#3224).
    for (const auto& client : m_state->clients) {
      if (client->chat.isEmpty() && client->motionWindow && client->motionWindow != m_state->window())
        State::endMotion(*client, QStringLiteral("another design became active"));
    }
    m_state->activated();
    m_state->scheduleComments(0);
  });
  connect(qApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
    if (state == Qt::ApplicationActive) m_state->activated();
  });
}

bool LiveServer::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_state->window() && event->type() == QEvent::WindowActivate) m_state->activated();
  return QObject::eventFilter(watched, event);
}

LiveServer::~LiveServer() {
  m_state->listener.close();
  if (m_state->manager) for (MainWindow* window : m_state->manager->windows()) window->setMcpAgents({}, {});
  for (const auto& client : m_state->clients) {
    if (client->socket) { client->socket->disconnect(this); client->socket->abort(); }
    if (ChatGate* gate = m_state->chatGate(*client); gate && !client->chat.isEmpty()) gate->connectionClosed(client->chat);
  }
  if (m_state->published) removeEndpoint(m_state->endpoint);
}

bool LiveServer::start(QString* error) {
  // ui_log's lines (mitcad#265): main() installs the ring for the whole run
  // (mcp/LogRing.hpp); this keeps it for a server started without it.
  installLogRing();
  if (!prepareDiscoveryDirectory(error)) {
    m_state->failed(error ? *error : tr("Unknown listener error"));
    return false;
  }
  // Removes the records of killed instances (mitcad#437) before a client
  // has to skip them.
  discover();
  // On Windows with SO_EXCLUSIVEADDRUSE (mitcad#945).
  if (!listenOnLoopback(m_state->listener, error)) {
    m_state->failed(error ? *error : tr("Unknown listener error"));
    return false;
  }
  auto& endpoint = m_state->endpoint;
  endpoint.instance = randomId();
  endpoint.token = randomId() + randomId();
  endpoint.pid = QCoreApplication::applicationPid();
  endpoint.port = m_state->listener.serverPort();
  if (!publishEndpoint(endpoint, error)) {
    m_state->listener.close();
    m_state->failed(error ? *error : tr("Unknown listener error"));
    return false;
  }
  m_state->published = true;
  m_state->unavailable.clear();
  if (m_state->window() && QGuiApplication::applicationState() == Qt::ApplicationActive) m_state->activated();
  else m_state->publishWindow();
  connect(&m_state->listener, &QTcpServer::newConnection, this, [this] { m_state->accept(); });
  qInfo().noquote() << "MCP live instance:" << endpoint.instance << "127.0.0.1:" << endpoint.port;
  // The agent indicator names them (mitcad#710).
  if (m_state->manager) for (MainWindow* window : m_state->manager->windows())
    window->setMcpListener(endpoint.instance, endpoint.port);
  return true;
}

} // namespace mitcad::mcp
