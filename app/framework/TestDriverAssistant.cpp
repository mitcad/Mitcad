// SPDX-License-Identifier: MIT
#include "TestDriver.hpp"
#include "../MainWindow.hpp"
#include "../agent/ChatPanel.hpp"
#include "../mcp/AssistantSetup.hpp"
#include "../mcp/AgentFolders.hpp"
#include "../mcp/ConnectAssistantDialog.hpp"

#include <algorithm>
#include <memory>
#include <utility>

#include <QAbstractButton>
#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QElapsedTimer>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QGlyphRun>
#include <QInputMethodEvent>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QMenu>
#include <QMessageBox>
#include <QPointer>
#include <QProcess>
#include <QPushButton>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSet>
#include <QTcpSocket>
#include <QTextCharFormat>
#include <QTextDocument>
#include <QTextLayout>
#include <QTimer>

namespace mitcad {

namespace {

// Waits on a separate client process (the isolated Claude Code stub, the
// bundled bridge): it starts slowly while a release build compiles beside
// the tests (0.67.0-rc2: 10 s was not enough under that load).
constexpr double kClientWaitSeconds = 60.0;

// Codex's waiting lines name a client that starts the local connection and
// how, never ChatGPT's chat window (mitcad#2823).
constexpr char kCodexWaiting[] = "Start a new Codex session to use MitCad: run codex in a terminal or open the Codex app";
constexpr char kCodexReconnect[] = "Codex disconnected: run codex in a terminal or open the Codex app to start a new session";

#ifndef Q_OS_WIN
// How long the window-activate step waits for the window system to activate
// the window before it records the activation itself (mitcad#1206).
constexpr qint64 kActivationWaitMs = 5000;
#endif

// The assistant choices of the dialog's first row (mitcad#706).
QList<QAbstractButton*> assistantChoices(QWidget* dialog) {
  QList<QAbstractButton*> choices;
  if (auto* row = dialog->findChild<QWidget*>(QStringLiteral("assistantClient"))) {
    for (QAbstractButton* button : row->findChildren<QAbstractButton*>()) {
      if (button->property("assistantClient").isValid()) choices << button;
    }
  }
  return choices;
}

// A scripted MCP client through the real bridge (mitcad#1123): it
// initializes as `label`, and its answers gather in its "answered" property
// (readAnswers).
QProcess* startScriptedClient(QObject* parent, const QString& name, const QString& label, const QString& version) {
  auto* bridge = new QProcess(parent);
  bridge->setObjectName(name);
  const QByteArray hello = QJsonDocument(QJsonObject{
      {QStringLiteral("jsonrpc"), QStringLiteral("2.0")}, {QStringLiteral("id"), 1},
      {QStringLiteral("method"), QStringLiteral("initialize")},
      {QStringLiteral("params"), QJsonObject{{QStringLiteral("protocolVersion"), QStringLiteral("2025-11-25")},
                                             {QStringLiteral("capabilities"), QJsonObject{}},
                                             {QStringLiteral("clientInfo"), QJsonObject{{QStringLiteral("name"), label},
                                                                                        {QStringLiteral("version"), version}}}}}})
      .toJson(QJsonDocument::Compact);
  QObject::connect(bridge, &QProcess::started, bridge, [bridge, hello] {
    bridge->write(hello + "\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
  });
  bridge->start(mcp::bundledBridge(), {QStringLiteral("mcp"), QStringLiteral("--connect")});
  return bridge;
}

QByteArray readAnswers(QProcess* bridge) {
  const QByteArray more = bridge->readAllStandardOutput();
  if (!more.isEmpty()) bridge->setProperty("answered", bridge->property("answered").toByteArray() + more);
  return bridge->property("answered").toByteArray();
}

bool clientConnected(const mcp::AgentIndicator* indicator, const QString& label) {
  if (indicator == nullptr) return false;
  const QList<mcp::ConnectedAgent>& agents = indicator->agents();
  return std::any_of(agents.cbegin(), agents.cend(), [&label](const mcp::ConnectedAgent& agent) { return agent.name == label; });
}

// Picks an assistant as a click does; a click on the chosen one refreshes it.
void chooseAssistant(QWidget* dialog, mcp::AssistantClient client) {
  for (QAbstractButton* button : assistantChoices(dialog)) {
    if (button->property("assistantClient").toInt() == int(client)) button->click();
  }
}

QString stateOf(const QLabel* status) { return status->property("assistantState").toString(); }
QString actionOf(const QPushButton* setup) { return setup->property("assistantAction").toString(); }

// The height a dialog has beyond what its contents need (mitcad#724). Its
// layouts are activated innermost first, so that a hint not refreshed yet
// cannot hide empty room.
int spareHeight(QWidget* dialog) {
  QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
  const QList<QWidget*> widgets = dialog->findChildren<QWidget*>();
  for (auto widget = widgets.crbegin(); widget != widgets.crend(); ++widget) {
    if (QLayout* inner = (*widget)->layout()) { inner->invalidate(); inner->activate(); }
  }
  QLayout* rows = dialog->layout();
  rows->invalidate();
  rows->activate();
  const int needed = qMax(rows->hasHeightForWidth() ? rows->totalHeightForWidth(dialog->width()) : rows->sizeHint().height(),
                          dialog->minimumSizeHint().height());
  return dialog->height() - needed;
}
}

void TestDriver::agentMenuChoice(const QString& row, const QString& state) {
  auto* indicator = m_main ? m_main->findChild<mcp::AgentIndicator*>(QStringLiteral("agentIndicator")) : nullptr;
  if (!indicator || !indicator->agentMenu()) { fail(m_line, QStringLiteral("the agent indicator is missing")); return; }
  if (state != QStringLiteral("on") && state != QStringLiteral("off")) {
    fail(m_line, QStringLiteral("agent-menu takes on or off")); return;
  }
  // As the menu opens: filled, then the row's checkmark clicked when it
  // differs (mitcad#1299).
  emit indicator->agentMenu()->aboutToShow();
  for (QAction* action : indicator->agentMenu()->actions()) {
    if (action->isCheckable() && action->property("agentRow").toString() == row) {
      const bool on = state == QStringLiteral("on");
      if (action->isChecked() != on) action->trigger();
      qInfo().noquote() << QStringLiteral("Agent menu: %1 %2").arg(row, state);
      return;
    }
  }
  fail(m_line, QStringLiteral("no row '%1' in the agent indicator's menu").arg(row));
}

void TestDriver::testAssistantSetup(const QString& mode) {
  if (mode == QStringLiteral("window-activate")) {
    if (!m_main) { fail(m_line, QStringLiteral("main window missing")); return; }
    // Titled as MainWindow::updateWindowTitle titles a design, and
    // modified: the published title is the label alone, without Qt's "[*]"
    // placeholder and the application's name and version (mitcad#1149,
    // mitcad#1209).
    m_main->setWindowTitle(QStringLiteral("%1[*] - MitCad %2")
                               .arg(qEnvironmentVariable("MITCAD_MCP_WINDOW_LABEL"), QCoreApplication::applicationVersion()));
    m_main->setWindowModified(true);
    // The top-level window: the main window may be a page of a document
    // frame (mitcad#1172), whose raise() would not raise the window, and an
    // X11 window under another one is not activated.
    QWidget* top = m_main->window();
    top->raise();
    top->activateWindow();
#ifdef Q_OS_WIN
    // Session 0 has no foreground desktop: deliver the activation event
    // that the ordinary window system sends after activateWindow().
    QEvent activation(QEvent::WindowActivate);
    QCoreApplication::sendEvent(top, &activation);
    qInfo().noquote() << "Assistant window activated";
#else
    // The window system delivers the activation later (X11: a FocusIn that
    // the process handles when its event loop next runs), and the MCP live
    // server records it only then. Under load a starved process recorded its
    // own step's activation after the other window's step had run, so the
    // other window was no longer the one active last (mitcad#1206). The step
    // therefore ends only once the window is active, after at least one turn
    // of the event loop, so that no activation of its own is still pending,
    // and then records the activation at the step's time: also when the
    // window was still active as Qt saw it (X11 keeps a window active for a
    // moment after it lost the focus), when no new activation arrives.
    const QPointer<QWidget> shown(top);
    const auto turned = std::make_shared<bool>(false);
    QTimer::singleShot(0, top, [turned] { *turned = true; });
    QElapsedTimer requested;
    requested.start();
    whenReady([shown, turned, requested] {
          return !shown || (*turned && (shown->isActiveWindow() || requested.elapsed() >= kActivationWaitMs));
        }, 10, QStringLiteral("the main window was not activated"), [this, shown] {
          if (!shown) { fail(m_line, QStringLiteral("main window missing")); return; }
          if (!shown->isActiveWindow()) {
            qInfo().noquote() << "Assistant window: the window system did not activate it; the step records it";
          }
          QEvent activation(QEvent::WindowActivate);
          QCoreApplication::sendEvent(shown, &activation);
          qInfo().noquote() << "Assistant window activated";
        });
#endif
    return;
  }
  mcp::ConnectAssistantDialog* dialog = nullptr;
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (top->isVisible()) {
      if (auto* candidate = dynamic_cast<mcp::ConnectAssistantDialog*>(top)) dialog = candidate;
    }
  }
  if (!dialog) { fail(m_line, QStringLiteral("Connect AI Assistant dialog missing")); return; }
  auto* config = dialog->findChild<QLineEdit*>(QStringLiteral("assistantConfigPath"));
  auto* setup = dialog->findChild<QPushButton*>(QStringLiteral("assistantSetup"));
  auto* status = dialog->findChild<QLabel*>(QStringLiteral("assistantConnectionState"));
  auto* result = dialog->findChild<QLabel*>(QStringLiteral("assistantSetupResult"));
  if (assistantChoices(dialog).size() != 4 || !config || !setup || !status || !result) {
    fail(m_line, QStringLiteral("assistant choices or setup controls missing")); return;
  }
  const QString work = qEnvironmentVariable("MITCAD_ASSISTANT_TEST_WORK");
  if (work.isEmpty()) { fail(m_line, QStringLiteral("assistant setup test requires an isolated work folder")); return; }
  const QString original = QStringLiteral("# Keep the user's comment\nmodel = 'unchanged'\n");
  // Connect is the consent for the folder shown: allowed after it, not before.
  const auto folderAllowed = [dialog] {
    const QString folder = QFileInfo(dialog->folder()).canonicalFilePath();
    return !folder.isEmpty() && mcp::savedAgentFolders().contains(folder);
  };
  if (mode == QStringLiteral("window-stale")) {
    chooseAssistant(dialog, mcp::AssistantClient::Codex);
    if (stateOf(status) == QStringLiteral("connected-elsewhere")) {
      fail(m_line, QStringLiteral("an unauthenticated stale window advertised a connected assistant")); return;
    }
  } else if (mode == QStringLiteral("window-local") || mode == QStringLiteral("window-other")) {
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    const bool local = mode == QStringLiteral("window-local");
    auto* indicator = m_main ? m_main->findChild<mcp::AgentIndicator*>(QStringLiteral("agentIndicator")) : nullptr;
    whenReady([indicator, status, setup, local] {
      return indicator && (indicator->state() == mcp::AgentIndicator::State::Connected) == local &&
          stateOf(status) == (local ? QStringLiteral("connected") : QStringLiteral("connected-elsewhere")) &&
          status->text().contains(local ? QStringLiteral("in this window") : QStringLiteral("in Second design")) &&
          !status->text().contains(QStringLiteral("[*]")) && !status->text().contains(QStringLiteral(" - MitCad")) &&
          (actionOf(setup) == QStringLiteral("disconnect")) == local;
    }, 6, QStringLiteral("assistant connection did not identify its own window"), [mode] {
      qInfo().noquote() << QStringLiteral("Assistant setup UI: %1").arg(mode);
    });
    return;
  } else if (mode == QStringLiteral("window-close-probing")) {
    // Closed while a window probe waits for its answer (mitcad#5867): the
    // probe's socket, deleted with the dialog, ends its connection then, and
    // its handlers must not run on the dialog being destroyed (they crashed
    // it). The stale window of tools/ui-mcp-window-test.py accepts and never
    // answers, so a probe waits there; the step closes the dialog as soon as
    // one does, and fails when a probe's handler marked its socket finished
    // while the socket was deleted.
    const QPointer<mcp::ConnectAssistantDialog> shown(dialog);
    const auto waiting = [](const QTcpSocket* socket) {
      return socket->state() == QAbstractSocket::ConnectedState &&
          !socket->property("windowProbeFinished").toBool();
    };
    whenReady([shown, waiting] {
      if (!shown) return false;
      const QList<QTcpSocket*> sockets = shown->findChildren<QTcpSocket*>();
      return std::any_of(sockets.begin(), sockets.end(), waiting);
    }, 10, QStringLiteral("no window probe waited for its answer"), [this, shown, waiting, mode] {
      if (!shown) { fail(m_line, QStringLiteral("Connect AI Assistant dialog missing")); return; }
      const int line = m_line;
      const QList<QTcpSocket*> sockets = shown->findChildren<QTcpSocket*>();
      for (QTcpSocket* socket : sockets) {
        if (!waiting(socket)) continue;
        connect(socket, &QObject::destroyed, this, [this, line](QObject* gone) {
          if (gone->property("windowProbeFinished").toBool()) {
            fail(line, QStringLiteral("a window probe's handler ran while the dialog was destroyed"));
          } else {
            qInfo().noquote() << "Assistant setup UI: a waiting window probe was deleted with the dialog";
          }
        });
      }
      shown->close(); // the Close button's action; the dialog deletes itself on close
      qInfo().noquote() << QStringLiteral("Assistant setup UI: %1").arg(mode);
    });
    return;
  } else if (mode == QStringLiteral("other")) {
    chooseAssistant(dialog, mcp::AssistantClient::Other);
    // Copy configuration is the primary button only, not again under Advanced.
    auto* advancedCopy = dialog->findChild<QPushButton*>(QStringLiteral("assistantCopyConfiguration"));
    if (stateOf(status) != QStringLiteral("manual") || actionOf(setup) != QStringLiteral("copy") ||
        !advancedCopy || !advancedCopy->isHidden()) {
      fail(m_line, QStringLiteral("generic client fallback has the wrong format or an automatic setup action")); return;
    }
    setup->click();
    const auto data = QJsonDocument::fromJson(QApplication::clipboard()->text().toUtf8());
    if (!data.object().contains(QStringLiteral("mcpServers"))) {
      fail(m_line, QStringLiteral("generic client fallback has the wrong format or an automatic setup action"));
    }
  } else if (mode == QStringLiteral("folder")) {
    chooseAssistant(dialog, mcp::AssistantClient::Other);
    auto* folder = dialog->findChild<QLabel*>(QStringLiteral("assistantFolder"));
    const QString path = QDir(work).filePath(QStringLiteral("explicitly allowed/new folder"));
    dialog->setFolder(path); // what Change… does with the chosen folder
    if (!folder || !folder->isVisibleTo(dialog) || !folder->toolTip().contains(QDir::toNativeSeparators(path)) ||
        mcp::savedAgentFolders().contains(QDir::cleanPath(path))) {
      fail(m_line, QStringLiteral("the folder line did not show the chosen folder, or allowed it before consent")); return;
    }
    setup->click(); // Copy configuration: another assistant's Connect
    QString reason;
    if (!QFileInfo(path).isDir() || !mcp::savedAgentFolders().contains(QFileInfo(path).canonicalFilePath()) ||
        mcp::agentDesignPath(QDir(path).filePath(QStringLiteral("design.mitcad")), true, false, reason).isEmpty() ||
        !mcp::agentDesignPath(QDir(work).filePath(QStringLiteral("outside.mitcad")), true, false, reason).isEmpty()) {
      fail(m_line, QStringLiteral("explicit folder consent did not preserve file access boundaries"));
    }
  } else if (mode == QStringLiteral("missing-claude")) {
#if !defined(Q_OS_WIN) && !defined(Q_OS_MACOS)
    // Claude Desktop's extensions do not install here: no action at all.
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
    if (stateOf(status) != QStringLiteral("unavailable") || setup->isVisibleTo(dialog)) {
      fail(m_line, QStringLiteral("Claude Desktop offered an action on a system it does not run on")); return;
    }
#endif
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    // The missing client is the state with its installation page before any
    // registration; without its CLI, Claude Code offers no Connect anyway.
    auto* anyway = dialog->findChild<QPushButton*>(QStringLiteral("assistantConnectAnyway"));
    if (stateOf(status) != QStringLiteral("not-installed") || actionOf(setup) != QStringLiteral("install") ||
        !status->text().contains(QStringLiteral("was not found")) || setup->text() != QStringLiteral("How to install") ||
        !anyway || anyway->isVisibleTo(dialog)) {
      fail(m_line, QStringLiteral("missing client was not reported before registration"));
    }
  } else if (mode == QStringLiteral("local-bin")) {
    // Claude Code's own installer puts it in the home's .local\bin and may
    // leave PATH without it (mitcad#956): found there, with this platform's
    // suffix, when the dialog is activated again or Check again is pressed;
    // its command then names it by its full path. The isolated home is
    // MITCAD_TEST_ASSISTANT_HOME, searched after the test's client folder.
    const QString home = QDir(work).filePath(QStringLiteral("user home"));
    const QString folder = QDir(home).filePath(QStringLiteral(".local/bin"));
#ifdef Q_OS_WIN
    const QString installed = QDir(folder).filePath(QStringLiteral("claude.exe"));
#else
    const QString installed = QDir(folder).filePath(QStringLiteral("claude"));
#endif
    auto* checkAgain = dialog->findChild<QPushButton*>(QStringLiteral("assistantCheckAgain"));
    auto* command = dialog->findChild<QLineEdit*>(QStringLiteral("assistantCommand"));
    const auto install = [installed, folder] {
      return QDir().mkpath(folder) && QFile::copy(qEnvironmentVariable("MITCAD_TEST_ASSISTANT_STUB"), installed) &&
          QFile::setPermissions(installed, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
    };
    const auto ready = [status, setup] {
      return stateOf(status) == QStringLiteral("ready") && actionOf(setup) == QStringLiteral("connect");
    };
    const auto missing = [status, setup, checkAgain, dialog] {
      return stateOf(status) == QStringLiteral("not-installed") && setup->text() == QStringLiteral("How to install") &&
          checkAgain->isVisibleTo(dialog);
    };
    QString problem;
    if (!checkAgain || !command) problem = QStringLiteral("Check again or the command missing");
    qputenv("MITCAD_TEST_ASSISTANT_HOME", home.toLocal8Bit());
    if (problem.isEmpty()) {
      chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
      if (!missing()) problem = QStringLiteral("a missing Claude Code did not offer Check again after How to install");
    }
    if (problem.isEmpty()) {
      checkAgain->click();
      if (!missing() || checkAgain->text() != QStringLiteral("Not found yet")) {
        problem = QStringLiteral("Check again without Claude Code did not say Not found yet");
      }
    }
    if (problem.isEmpty() && !install()) problem = QStringLiteral("Claude Code in the isolated .local/bin could not be prepared");
    if (problem.isEmpty()) {
      // What the window system sends when the user comes back to the dialog.
      QEvent activation(QEvent::ActivationChange);
      QCoreApplication::sendEvent(dialog, &activation);
      const QString expected = QDir::toNativeSeparators(QFileInfo(installed).canonicalFilePath());
      if (!ready() || checkAgain->isVisibleTo(dialog)) {
        problem = QStringLiteral("Claude Code in .local/bin was not found on activation: ") + status->text();
      } else if (!command->text().contains(expected)) {
        problem = QStringLiteral("the command did not name Claude Code by its full path: ") + command->text();
      }
    }
    if (problem.isEmpty()) {
      QFile::remove(installed);
      checkAgain->setText(QStringLiteral("Check again"));
      checkAgain->click();
      if (!missing()) problem = QStringLiteral("Check again did not see Claude Code removed: ") + status->text();
    }
    if (problem.isEmpty()) {
      if (!install()) problem = QStringLiteral("Claude Code in the isolated .local/bin could not be prepared again");
      else {
        checkAgain->click();
        if (!ready()) problem = QStringLiteral("Check again did not find Claude Code in .local/bin: ") + status->text();
      }
    }
    // Back to the other modes' environment: the test's client folder only.
    qunsetenv("MITCAD_TEST_ASSISTANT_HOME");
    QDir(home).removeRecursively();
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    if (!problem.isEmpty()) { fail(m_line, problem); return; }
  } else if (mode == QStringLiteral("claude")) {
    const QString executable = QDir(qEnvironmentVariable("MITCAD_TEST_ASSISTANT_EXECUTABLES"))
#ifdef Q_OS_WIN
        .filePath(QStringLiteral("claude.exe"));
#else
        .filePath(QStringLiteral("claude"));
#endif
    if (!QFile::copy(qEnvironmentVariable("MITCAD_TEST_ASSISTANT_STUB"), executable)) {
      fail(m_line, QStringLiteral("isolated Claude client could not be prepared")); return;
    }
    QFile::setPermissions(executable, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    if (stateOf(status) != QStringLiteral("ready") || actionOf(setup) != QStringLiteral("connect")) {
      fail(m_line, QStringLiteral("installed Claude Code did not offer Connect")); return;
    }
    QTimer::singleShot(100, dialog, [] {
      for (QWidget* top : QApplication::topLevelWidgets()) {
        if (auto* question = qobject_cast<QMessageBox*>(top); question &&
            dialogMatches(question, QRegularExpression(QStringLiteral("^Replace MitCad Connection$|is already connected to another MitCad installation\\.")))) {
          question->button(QMessageBox::Yes)->click();
        }
      }
    });
    // Establish the driver's wait before a nested confirmation event loop
    // can advance the script to another client choice.
    QTimer::singleShot(0, setup, [setup] { setup->click(); });
    const bool failure = !qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_FAIL") ||
                         !qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_CORRUPT") ||
                         !qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_CONCURRENT");
    // Waiting has no button: the next step is a new Claude Code session.
    whenReady([status, result, setup, failure, work, dialog] {
      return QFileInfo(QDir(work).filePath(QStringLiteral("claude-registration-argv.json"))).isFile() &&
          setup->isEnabled() && (failure ? !result->text().isEmpty() && result->property("setupError").toBool() &&
                                               stateOf(status) == QStringLiteral("failed") && actionOf(setup) == QStringLiteral("retry")
          : stateOf(status) == QStringLiteral("waiting") && actionOf(setup).isEmpty() && !setup->isVisibleTo(dialog));
    }, kClientWaitSeconds, QStringLiteral("Claude registration did not reach its verified state"), [this, dialog, failure, work] {
      if (!failure) {
        const auto backups = QDir(work).entryList({QStringLiteral("claude.json.mitcad-backup-*")}, QDir::Files);
        dialog->connectAssistant(); // what Connect did, once more
        if (QDir(work).entryList({QStringLiteral("claude.json.mitcad-backup-*")}, QDir::Files) != backups) {
          fail(m_line, QStringLiteral("repeating Claude registration made another backup"));
        }
      }
    });
  } else if (mode == QStringLiteral("reconnect-start") || mode == QStringLiteral("reconnect-again")) {
    // An actual scripted MCP client through the real bridge (mitcad#1123).
    // Settings were registered by the preceding Claude Code setup step.
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    const bool again = mode == QStringLiteral("reconnect-again");
    if (again) {
      // Disconnect stuck (mitcad#1289, blocked since mitcad#1299): Allow
      // allows Claude Code again, and the reconnect step follows.
      if (stateOf(status) != QStringLiteral("blocked") || actionOf(setup) != QStringLiteral("allow") ||
          setup->text() != QStringLiteral("Allow") || status->text() != QStringLiteral("Blocked in the assistant menu")) {
        fail(m_line, QStringLiteral("the blocked Claude Code did not offer Allow: ") + status->text()); return;
      }
      setup->click();
    }
    if (stateOf(status) != QStringLiteral("waiting") ||
        status->text().contains(QStringLiteral("/mcp")) != again) {
      fail(m_line, QStringLiteral("Claude Code's initial/reconnect step is wrong: ") + status->text()); return;
    }
    auto* bridge = new QProcess(dialog);
    bridge->setObjectName(QStringLiteral("assistantReconnectClient"));
    connect(bridge, &QProcess::started, bridge, [bridge] {
      bridge->write("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{"
                    "\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},"
                    "\"clientInfo\":{\"name\":\"claude-code\",\"version\":\"test\"}}}\n"
                    "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    });
    bridge->start(mcp::bundledBridge(),
                  {QStringLiteral("mcp"), QStringLiteral("--connect")});
    whenReady([status, setup] {
      return stateOf(status) == QStringLiteral("connected") && actionOf(setup) == QStringLiteral("disconnect") &&
          status->text().contains(QStringLiteral("Claude Code"));
    }, kClientWaitSeconds, QStringLiteral("the scripted Claude Code client did not connect"));
  } else if (mode == QStringLiteral("reconnect-disconnect") || mode == QStringLiteral("reconnect-eof")) {
    auto* bridge = dialog->findChild<QProcess*>(QStringLiteral("assistantReconnectClient"));
    if (!bridge || bridge->state() == QProcess::NotRunning || stateOf(status) != QStringLiteral("connected")) {
      fail(m_line, QStringLiteral("the scripted assistant is not connected")); return;
    }
    if (mode == QStringLiteral("reconnect-disconnect")) {
      if (!setup->toolTip().contains(QStringLiteral("keeps your assistant setup"))) {
        fail(m_line, QStringLiteral("Disconnect does not explain that setup is kept")); return;
      }
      setup->click();
      // Disconnect sticks (mitcad#1289): the bridge stays up (mitcad#1288)
      // and is refused when it connects again, and a new Claude Code client
      // is refused at its initialize, until Allow allows Claude Code
      // (mitcad#1299: the row blocked in the assistant menu).
      auto* refused = new QProcess(dialog);
      refused->setObjectName(QStringLiteral("assistantRefusedClient"));
      connect(refused, &QProcess::started, refused, [refused] {
        refused->write("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{"
                       "\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},"
                       "\"clientInfo\":{\"name\":\"claude-code\",\"version\":\"new\"}}}\n");
      });
      refused->start(mcp::bundledBridge(), {QStringLiteral("mcp"), QStringLiteral("--connect")});
      whenReady([bridge, refused, status, setup] {
        const QByteArray more = refused->readAllStandardOutput();
        if (!more.isEmpty()) refused->setProperty("answered", refused->property("answered").toByteArray() + more);
        return bridge->state() != QProcess::NotRunning && stateOf(status) == QStringLiteral("blocked") &&
            actionOf(setup) == QStringLiteral("allow") && setup->text() == QStringLiteral("Allow") &&
            status->text() == QStringLiteral("Blocked in the assistant menu") &&
            refused->property("answered").toByteArray().contains("Blocked in MitCad: check Claude Code");
      }, 15, QStringLiteral("Disconnect did not keep Claude Code's clients out"), [bridge, refused] {
        // Both clients go away; the dialog stays disconnected.
        bridge->closeWriteChannel();
        refused->closeWriteChannel();
        for (QProcess* process : {bridge, refused}) {
          connect(process, &QProcess::finished, process, &QObject::deleteLater);
        }
      });
      return;
    }
    bridge->closeWriteChannel(); // the client went away, rather than Disconnect
    whenReady([bridge, status, setup] {
      return bridge->state() == QProcess::NotRunning && stateOf(status) == QStringLiteral("waiting") &&
          status->text().contains(QStringLiteral("/mcp › mitcad › Reconnect")) && actionOf(setup).isEmpty();
    }, 10, QStringLiteral("disconnect did not show Claude Code's reconnect step"), [bridge] { bridge->deleteLater(); });
  } else if (mode == QStringLiteral("reconnect-line")) {
    // A new dialog restores the runtime history and remembered choice;
    // the indicator's Connect action is one click away after disconnect.
    bool claudeChosen = false;
    for (QAbstractButton* button : assistantChoices(dialog)) {
      if (button->isChecked() && button->property("assistantClient").toInt() == int(mcp::AssistantClient::ClaudeCode)) {
        claudeChosen = true;
      }
    }
    // Still blocked (mitcad#1289), and the indicator's menu shows its row
    // unchecked, blocked (mitcad#1299), and the block beside "No assistant".
    auto* indicator = m_main ? m_main->findChild<mcp::AgentIndicator*>(QStringLiteral("agentIndicator")) : nullptr;
    bool allowOffered = false;
    if (indicator && indicator->agentMenu()) {
      emit indicator->agentMenu()->aboutToShow(); // fills it, as when it opens
      for (QAction* action : indicator->agentMenu()->actions()) {
        if (action->objectName() == QStringLiteral("incomingAgent") &&
            action->property("agentRow").toString() == QStringLiteral("Claude Code") && action->isCheckable() &&
            !action->isChecked() && action->text().endsWith(QStringLiteral("\tblocked"))) {
          allowOffered = true;
        }
      }
      allowOffered = allowOffered && indicator->shownText() == QStringLiteral("No assistant · 1 blocked");
    }
    if (!claudeChosen || stateOf(status) != QStringLiteral("blocked") || !allowOffered) {
      fail(m_line, QStringLiteral("reopening setup lost the selected assistant or its disconnected state: ") +
                       status->text()); return;
    }
  } else if (mode == QStringLiteral("indicator-client") || mode == QStringLiteral("indicator-allowed")) {
    // The assistant menu's checkmarks (mitcad#1299): a scripted Claude Code
    // client connects; once its row is checked again, a new one connects.
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    auto* indicator = m_main ? m_main->findChild<mcp::AgentIndicator*>(QStringLiteral("agentIndicator")) : nullptr;
    const bool again = mode == QStringLiteral("indicator-allowed");
    startScriptedClient(dialog, again ? QStringLiteral("assistantIndicatorAgain") : QStringLiteral("assistantIndicatorClient"),
                        QStringLiteral("claude-code"), mode);
    whenReady([indicator, status, setup] {
      return clientConnected(indicator, QStringLiteral("claude-code")) && stateOf(status) == QStringLiteral("connected") &&
          actionOf(setup) == QStringLiteral("disconnect") && !indicator->shownText().contains(QStringLiteral("blocked"));
    }, 15, QStringLiteral("the scripted Claude Code client did not connect"), [dialog, again, mode] {
      if (again) {
        // Every scripted client goes away (the first one's bridge too, which
        // may have connected again on its own).
        for (QProcess* process : dialog->findChildren<QProcess*>()) {
          if (process->objectName().startsWith(QStringLiteral("assistantIndicator"))) {
            process->closeWriteChannel();
            connect(process, &QProcess::finished, process, &QObject::deleteLater);
          }
        }
      }
      qInfo().noquote() << QStringLiteral("Assistant setup UI: %1").arg(mode);
    });
    return;
  } else if (mode == QStringLiteral("indicator-blocked")) {
    // Unchecked in the menu (agent-menu 'Claude Code' off): the client was
    // disconnected, a new one is refused at its initialize with the row's
    // name, the indicator says the block, and Connect AI Assistant reads
    // Blocked in the assistant menu with Allow (mitcad#1299).
    auto* indicator = m_main ? m_main->findChild<mcp::AgentIndicator*>(QStringLiteral("agentIndicator")) : nullptr;
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    QProcess* refused = startScriptedClient(dialog, QStringLiteral("assistantIndicatorRefused"), QStringLiteral("claude-code"),
                                            QStringLiteral("refused"));
    whenReady([indicator, refused, status, setup] {
      return indicator && !clientConnected(indicator, QStringLiteral("claude-code")) &&
          indicator->shownText().endsWith(QStringLiteral(" · 1 blocked")) &&
          indicator->loggedText().endsWith(QStringLiteral(" · 1 blocked")) && stateOf(status) == QStringLiteral("blocked") &&
          status->text() == QStringLiteral("Blocked in the assistant menu") && actionOf(setup) == QStringLiteral("allow") &&
          setup->text() == QStringLiteral("Allow") &&
          readAnswers(refused).contains("Blocked in MitCad: check Claude Code under Incoming connections");
    }, 15, QStringLiteral("unchecking Claude Code did not disconnect and block it"), [refused, mode] {
      refused->closeWriteChannel();
      QObject::connect(refused, &QProcess::finished, refused, &QObject::deleteLater);
      qInfo().noquote() << QStringLiteral("Assistant setup UI: %1").arg(mode);
    });
    return;
  } else if (mode == QStringLiteral("bundle")) {
    auto* anyway = dialog->findChild<QPushButton*>(QStringLiteral("assistantConnectAnyway"));
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
    if (stateOf(status) != QStringLiteral("not-installed") || actionOf(setup) != QStringLiteral("install") ||
        setup->text() != QStringLiteral("Get Claude Desktop") || !anyway || !anyway->isVisibleTo(dialog)) {
      fail(m_line, QStringLiteral("missing Claude Desktop did not offer its download and Connect anyway")); return;
    }
    // The isolated stand-in for an installed Claude Desktop.
    QFile marker(QDir(qEnvironmentVariable("MITCAD_TEST_ASSISTANT_EXECUTABLES")).filePath(QStringLiteral("claude-desktop")));
    if (!marker.open(QIODevice::WriteOnly)) { fail(m_line, QStringLiteral("isolated Claude Desktop could not be prepared")); return; }
    marker.close();
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
    if (actionOf(setup) != QStringLiteral("connect") || anyway->isVisibleTo(dialog)) {
      fail(m_line, QStringLiteral("installed Claude Desktop did not offer Connect")); return;
    }
    // Not found is a guess: Connect anyway runs the same setup.
    marker.remove();
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
    anyway->click();
    if (!QFileInfo(dialog->property("assistantBundlePath").toString()).isFile() || stateOf(status) != QStringLiteral("waiting") ||
        actionOf(setup) != QStringLiteral("reopen") || setup->text() != QStringLiteral("Open in Claude Desktop again")) {
      fail(m_line, QStringLiteral("native MCP Bundle was not prepared for the isolated installer"));
    }
  } else if (mode == QStringLiteral("packaged-claude")) {
#ifdef Q_OS_WIN
    // Claude Desktop from the Microsoft Store (mitcad#763): no application
    // takes the extension (MITCAD_TEST_ASSISTANT_BUNDLE_OPEN=none, not the
    // registry), and its package is a folder in the isolated LOCALAPPDATA,
    // its settings folder one in the isolated APPDATA.
    const bool bundleOpenSet = qEnvironmentVariableIsSet("MITCAD_TEST_ASSISTANT_BUNDLE_OPEN");
    const QByteArray bundleOpen = qgetenv("MITCAD_TEST_ASSISTANT_BUNDLE_OPEN");
    qputenv("MITCAD_TEST_ASSISTANT_BUNDLE_OPEN", "none");
    const QString localAppData = QDir(work).filePath(QStringLiteral("local-app-data"));
    const QString roamingAppData = QDir(work).filePath(QStringLiteral("roaming-app-data"));
    const QString package = QDir(localAppData).filePath(QStringLiteral("Packages/") + QLatin1String(mcp::kClaudeDesktopPackageFamily));
    const QString bundle = QDir(work).filePath(QStringLiteral("assistant-setup/mitcad-desktop.mcpb"));
    auto* anyway = dialog->findChild<QPushButton*>(QStringLiteral("assistantConnectAnyway"));
    auto* openDesktop = dialog->findChild<QPushButton*>(QStringLiteral("assistantOpenDesktop"));
    const auto installFirst = [status, setup, openDesktop, dialog] {
      return stateOf(status) == QStringLiteral("failed") && status->text() == QStringLiteral("Install Claude Desktop first") &&
          actionOf(setup) == QStringLiteral("install") && setup->text() == QStringLiteral("Get Claude Desktop") &&
          !openDesktop->isVisibleTo(dialog);
    };
    QString problem;
    if (!anyway || !openDesktop) {
      problem = QStringLiteral("Connect anyway or Open Claude Desktop missing");
    }
    // No Claude Desktop at all: Install Claude Desktop first, as before.
    if (problem.isEmpty()) {
      chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
      if (stateOf(status) != QStringLiteral("not-installed") || !anyway->isVisibleTo(dialog)) {
        problem = QStringLiteral("missing Claude Desktop did not offer Connect anyway");
      }
    }
    if (problem.isEmpty()) {
      anyway->click();
      if (!installFirst()) {
        problem = QStringLiteral("no Claude Desktop and no extension handler did not say Install Claude Desktop first: ") +
                  status->text();
      }
    }
    // What an uninstalled Claude Desktop leaves behind, its settings folder
    // and a package folder of another family: found enough to offer Connect,
    // but no application, so Install Claude Desktop first.
    if (problem.isEmpty() && (!QDir().mkpath(QDir(roamingAppData).filePath(QStringLiteral("Claude"))) ||
                              !QDir().mkpath(QDir(localAppData).filePath(QStringLiteral("Packages/Claude_other123"))))) {
      problem = QStringLiteral("isolated Claude Desktop settings folder could not be prepared");
    }
    if (problem.isEmpty()) {
      chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
      if (stateOf(status) != QStringLiteral("ready") || actionOf(setup) != QStringLiteral("connect")) {
        problem = QStringLiteral("Claude Desktop's settings folder did not offer Connect");
      }
    }
    if (problem.isEmpty()) {
      setup->click();
      if (!installFirst()) {
        problem = QStringLiteral("Claude Desktop's settings folder alone did not say Install Claude Desktop first: ") +
                  status->text();
      }
    }
    // The package there: Connect, then the extension's installation in
    // Claude Desktop with the saved file shown, never Install Claude Desktop.
    if (problem.isEmpty() && !QDir().mkpath(package)) {
      problem = QStringLiteral("isolated Claude Desktop package could not be prepared");
    }
    if (problem.isEmpty()) {
      chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
      if (stateOf(status) != QStringLiteral("ready") || actionOf(setup) != QStringLiteral("connect") || anyway->isVisibleTo(dialog)) {
        problem = QStringLiteral("packaged Claude Desktop did not offer Connect");
      }
    }
    if (problem.isEmpty()) {
      setup->click();
      if (stateOf(status) != QStringLiteral("install-extension") || actionOf(setup) != QStringLiteral("reveal") ||
          status->text() != QStringLiteral("Install the extension in Claude Desktop") ||
          setup->text() != QStringLiteral("Show in Explorer") || !openDesktop->isVisibleTo(dialog) ||
          openDesktop->text() != QStringLiteral("Open Claude Desktop") || !result->isVisibleTo(dialog) ||
          !result->text().contains(QStringLiteral("Extensions")) || !result->text().contains(QStringLiteral("drag")) ||
          !result->text().contains(QStringLiteral("Install Extension")) ||
          !result->text().contains(QDir::toNativeSeparators(bundle)) || !QFileInfo(bundle).isFile()) {
        problem = QStringLiteral("packaged Claude Desktop without an extension handler did not offer the extension's "
                                 "installation: ") + status->text() + QStringLiteral(" / ") + result->text();
      }
    }
    if (problem.isEmpty()) {
      setup->click();
      openDesktop->click();
      if (QDir::cleanPath(dialog->property("assistantShownPath").toString()) != QDir::cleanPath(bundle) ||
          !dialog->property("assistantOpenedDesktop").toBool()) {
        problem = QStringLiteral("Show in Explorer or Open Claude Desktop did not point at the saved extension");
      }
    }
    // The extension installed in the package's settings folder and no
    // client connected (mitcad#1288): Claude Desktop's to start again, not
    // the installation's instructions. One that starts another MitCad's
    // bridge is installed again; without it, the instructions as before.
    const QString extension = QDir(package).filePath(
        QStringLiteral("LocalCache/Roaming/Claude/Claude Extensions/local.mcpb.mitcad-developers.mitcad-desktop"));
    const auto installExtension = [&extension](const QString& bridge) {
      QFile manifest(QDir(extension).filePath(QStringLiteral("manifest.json")));
      return QDir().mkpath(extension) && manifest.open(QIODevice::WriteOnly | QIODevice::Truncate) &&
          manifest.write(QJsonDocument(mcp::assistantBundleManifest(bridge, true, QStringLiteral("win32"))).toJson()) > 0;
    };
    const auto refreshed = [dialog] {
      QEvent activation(QEvent::ActivationChange); // as when back from Claude Desktop
      QCoreApplication::sendEvent(dialog, &activation);
    };
    if (problem.isEmpty() && !installExtension(QStringLiteral("C:/Other MitCad/mitcad-cli.exe"))) {
      problem = QStringLiteral("isolated Claude Desktop extension could not be prepared");
    }
    if (problem.isEmpty()) {
      refreshed();
      if (stateOf(status) != QStringLiteral("install-extension")) {
        problem = QStringLiteral("another MitCad's extension counted as this one's: ") + status->text();
      }
    }
    if (problem.isEmpty() && !installExtension(mcp::registeredBridge().program)) {
      problem = QStringLiteral("isolated Claude Desktop extension could not be prepared");
    }
    if (problem.isEmpty()) {
      refreshed();
      if (stateOf(status) != QStringLiteral("installed-not-connected") ||
          status->text() != QStringLiteral("Installed in Claude Desktop, not connected: turn the MitCad extension off "
                                           "and on in Claude Desktop, or start a new chat") ||
          setup->isVisibleTo(dialog) || !openDesktop->isVisibleTo(dialog) || result->isVisibleTo(dialog)) {
        problem = QStringLiteral("the installed extension without a client did not say installed, not connected: ") +
                  status->text() + QStringLiteral(" / ") + result->text();
      }
    }
    if (problem.isEmpty()) {
      // Chosen again (a new look), still the same: not the installation.
      chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
      if (stateOf(status) != QStringLiteral("installed-not-connected")) {
        problem = QStringLiteral("choosing Claude Desktop again lost the installed extension: ") + status->text();
      }
    }
    if (problem.isEmpty()) {
      QDir(extension).removeRecursively();
      chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
      setup->click();
      if (stateOf(status) != QStringLiteral("install-extension") || actionOf(setup) != QStringLiteral("reveal")) {
        problem = QStringLiteral("without the extension, Connect did not offer its installation again: ") + status->text();
      }
    }
    // Claude Desktop uninstalled meanwhile: Open Claude Desktop does not do
    // nothing, the state becomes Install Claude Desktop first.
    if (problem.isEmpty()) {
      dialog->setProperty("assistantOpenedDesktop", false);
      QDir(package).removeRecursively();
      openDesktop->click();
      if (!installFirst() || dialog->property("assistantOpenedDesktop").toBool() || result->isVisibleTo(dialog)) {
        problem = QStringLiteral("Open Claude Desktop without Claude Desktop did not say Install Claude Desktop first: ") +
                  status->text();
      }
    }
    // Back to the other modes' environment: no Claude Desktop folders, the
    // captured installer.
    if (bundleOpenSet) qputenv("MITCAD_TEST_ASSISTANT_BUNDLE_OPEN", bundleOpen);
    else qunsetenv("MITCAD_TEST_ASSISTANT_BUNDLE_OPEN");
    QDir(localAppData).removeRecursively();
    QDir(roamingAppData).removeRecursively();
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeDesktop);
    if (!problem.isEmpty()) { fail(m_line, problem); return; }
#else
    fail(m_line, QStringLiteral("packaged-claude runs on Windows only")); return;
#endif
  } else if (mode == QStringLiteral("codex-session")) {
    // A local Codex session after setup (mitcad#2823): a scripted client
    // named as the Codex CLI names itself, through the real bridge, takes
    // the waiting line to Connected: Codex; when it goes away, the line
    // says how to start a new session. Codex's setup ran in the step
    // `codex` before.
    chooseAssistant(dialog, mcp::AssistantClient::Codex);
    if (stateOf(status) != QStringLiteral("waiting") || status->text() != QLatin1String(kCodexWaiting) ||
        setup->isVisibleTo(dialog)) {
      fail(m_line, QStringLiteral("Codex was not waiting for its first session: ") + status->text()); return;
    }
    QProcess* codex = startScriptedClient(dialog, QStringLiteral("assistantCodexClient"), QStringLiteral("codex-mcp-client"),
                                          QStringLiteral("test"));
    whenReady([status, setup] {
      return stateOf(status) == QStringLiteral("connected") &&
          status->text().startsWith(QStringLiteral("✓ Connected: Codex")) && actionOf(setup) == QStringLiteral("disconnect");
    }, kClientWaitSeconds, QStringLiteral("the scripted Codex client did not connect"), [this, codex, status, setup, mode] {
      codex->closeWriteChannel(); // the session ended, rather than Disconnect
      whenReady([codex, status, setup] {
        return codex->state() == QProcess::NotRunning && stateOf(status) == QStringLiteral("waiting") &&
            status->text() == QLatin1String(kCodexReconnect) && actionOf(setup).isEmpty();
      }, 15, QStringLiteral("the ended Codex session did not show how to start a new one"), [codex, mode] {
        codex->deleteLater();
        qInfo().noquote() << QStringLiteral("Assistant setup UI: %1").arg(mode);
      });
    });
    return;
  } else if (mode == QStringLiteral("blocked")) {
    chooseAssistant(dialog, mcp::AssistantClient::Codex);
    config->setText(QDir(work).filePath(QStringLiteral("managed/config.toml")));
    emit config->editingFinished(); // as when the field loses focus
    if (actionOf(setup) != QStringLiteral("connect")) { fail(m_line, QStringLiteral("managed Codex settings did not offer Connect")); return; }
    setup->click();
    if (!result->property("setupError").toBool() || !result->text().contains(QStringLiteral("Managed")) ||
        stateOf(status) != QStringLiteral("failed") || !status->text().contains(QStringLiteral("Managed"))) {
      fail(m_line, QStringLiteral("managed settings were not protected"));
    }
  } else if (mode == QStringLiteral("codex")) {
    if (!mcp::savedAgentFolders().isEmpty()) {
      fail(m_line, QStringLiteral("opening the dialog allowed a folder")); return;
    }
    // Claude Code's configuration with Advanced open, then Codex's shorter
    // one: the dialog gives the height back (mitcad#724), and again when
    // Advanced closes.
    auto* advancedToggle = dialog->findChild<QAbstractButton*>(QStringLiteral("assistantAdvancedToggle"));
    if (!advancedToggle) { fail(m_line, QStringLiteral("Advanced's toggle missing")); return; }
    chooseAssistant(dialog, mcp::AssistantClient::ClaudeCode);
    if (!advancedToggle->isChecked()) advancedToggle->click();
    chooseAssistant(dialog, mcp::AssistantClient::Codex);
    if (const int spare = spareHeight(dialog); spare > 4) {
      fail(m_line, QStringLiteral("Codex's Advanced left %1 px of empty height").arg(spare)); return;
    }
    advancedToggle->click();
    if (const int spare = spareHeight(dialog); spare > 4) {
      fail(m_line, QStringLiteral("closing Advanced left %1 px of empty height").arg(spare)); return;
    }
    chooseAssistant(dialog, mcp::AssistantClient::Codex);
    auto* copy = dialog->findChild<QPushButton*>(QStringLiteral("assistantCopyCommand"));
    auto* copyConfiguration = dialog->findChild<QPushButton*>(QStringLiteral("assistantCopyConfiguration"));
    auto* advanced = dialog->findChild<QWidget*>(QStringLiteral("assistantAdvanced"));
    if (!copy || !copyConfiguration || !advanced) { fail(m_line, QStringLiteral("Advanced's copy buttons missing")); return; }
    // The words (mitcad#724): "ChatGPT / Codex" on its choice only; Advanced's
    // labels without a colon, the folder's button word, and the command
    // named PowerShell's on Windows.
    QString tile, tileTip;
    for (QAbstractButton* button : assistantChoices(dialog)) {
      if (button->property("assistantClient").toInt() == int(mcp::AssistantClient::Codex)) {
        tile = button->text();
        tileTip = button->toolTip();
      }
    }
    // Its tooltip names the clients that read Codex's settings (mitcad#2823).
    if (!tileTip.startsWith(QStringLiteral("The Codex CLI or the Codex app")) ||
        !tileTip.contains(QStringLiteral("ChatGPT's chat window cannot connect"))) {
      fail(m_line, QStringLiteral("Codex's choice does not name the clients that connect: ") + tileTip); return;
    }
    auto* configTitle = dialog->findChild<QLabel*>(QStringLiteral("assistantConfigTitle"));
    auto* chooseConfig = dialog->findChild<QPushButton*>(QStringLiteral("assistantChooseConfig"));
    auto* commandBox = dialog->findChild<QWidget*>(QStringLiteral("assistantCommandBox"));
    auto* commandTitle = commandBox ? commandBox->findChild<QLabel*>() : nullptr;
#ifdef Q_OS_WIN
    const QString commandWord = QStringLiteral("PowerShell command");
#else
    const QString commandWord = QStringLiteral("Command");
#endif
    if (tile != QStringLiteral("ChatGPT / Codex") || !configTitle || configTitle->text() != QStringLiteral("Codex settings file") ||
        !chooseConfig || chooseConfig->text() != QStringLiteral("Change…") || !commandTitle || commandTitle->text() != commandWord) {
      fail(m_line, QStringLiteral("Codex's choice or Advanced's labels and buttons have the wrong words")); return;
    }
    copy->click();
    // Only the words that need it are quoted.
    if (!QApplication::clipboard()->text().contains(QStringLiteral("CODEX_HOME")) ||
        !QApplication::clipboard()->text().contains(QStringLiteral(" mcp add mitcad-desktop "))) {
      fail(m_line, QStringLiteral("copied command omitted the selected Codex home")); return;
    }
    // A settings file the CLI cannot address: the configuration, no command.
    const QString selected = config->text();
    config->setText(QDir(work).filePath(QStringLiteral("custom.toml")));
    emit config->editingFinished(); // as when the field loses focus
    copyConfiguration->click();
    if (copy->isVisibleTo(advanced) || !QApplication::clipboard()->text().startsWith(QStringLiteral("[mcp_servers.mitcad-desktop]"))) {
      fail(m_line, QStringLiteral("nonstandard Codex settings copied a misleading CLI registration")); return;
    }
    config->setText(selected);
    emit config->editingFinished();
    if (actionOf(setup) != QStringLiteral("connect")) { fail(m_line, QStringLiteral("Codex did not offer Connect")); return; }
    if (status->text() != QStringLiteral("Ready to connect Codex")) {
      fail(m_line, QStringLiteral("Codex's state line did not name it Codex: ") + status->text()); return;
    }
    setup->click();
    if (!dialog->folder().isEmpty() && !folderAllowed()) {
      fail(m_line, QStringLiteral("Connect did not allow the folder shown")); return;
    }
    const bool failure = !qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_FAIL") ||
                         !qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_CORRUPT") ||
                         !qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_CONCURRENT");
    const QString expected = original + (!qEnvironmentVariableIsEmpty("MITCAD_TEST_ASSISTANT_CONCURRENT")
        ? QStringLiteral("# Concurrent user edit\n") : QString());
    whenReady([status, result, setup, failure, dialog] {
      return setup->isEnabled() && (failure ? result->property("setupError").toBool() && stateOf(status) == QStringLiteral("failed")
          : stateOf(status) == QStringLiteral("waiting") && !setup->isVisibleTo(dialog));
    }, kClientWaitSeconds, QStringLiteral("assistant registration did not reach the expected setup state"),
      [this, config, dialog, status, failure, original, expected] {
        if (!failure && status->text() != QLatin1String(kCodexWaiting)) {
          fail(m_line, QStringLiteral("Codex's waiting line does not name its next step: ") + status->text()); return;
        }
        QString content, error;
        if (!mcp::readAssistantConfiguration(config->text(), content, error)) { fail(m_line, error); return; }
        if (!content.startsWith(original) || (failure && content != expected)) {
          fail(m_line, QStringLiteral("assistant setup changed unrelated text or failed to restore a rejected write")); return;
        }
        if (!failure) {
          const QDir folder(QFileInfo(config->text()).absolutePath());
          const auto backups = folder.entryList({QStringLiteral("*.mitcad*backup-*")}, QDir::Files);
          dialog->connectAssistant(); // An existing matching entry is idempotent.
          if (folder.entryList({QStringLiteral("*.mitcad*backup-*")}, QDir::Files) != backups) {
            fail(m_line, QStringLiteral("repeating assistant setup made another backup"));
          }
        }
      });
  } else if (mode == QStringLiteral("disconnect-other")) {
    // Disconnect ends the chosen assistant's clients only and names them
    // while others stay connected; with Other chosen, by the client's own
    // label (mitcad#724). A dialog of the driver's own, never shown, whose
    // host lists a Claude Code client and an `example-client`.
    const QDateTime since = QDateTime::currentDateTime();
    auto connected = std::make_shared<QList<mcp::ConnectedAgent>>(QList<mcp::ConnectedAgent>{
        {QStringLiteral("claude-code"), QStringLiteral("1.0"), since, QStringLiteral("claude"), false},
        {QStringLiteral("example-client"), QStringLiteral("1.0"), since, QStringLiteral("example"), false}});
    mcp::ConnectAssistantDialog::Host host{[connected] { return *connected; },
        [connected](const QStringList& ids) {
          connected->removeIf([&ids](const mcp::ConnectedAgent& agent) { return ids.contains(agent.id); });
        },
        work, {}, {}};
    std::unique_ptr<mcp::ConnectAssistantDialog> own(new mcp::ConnectAssistantDialog(std::move(host)));
    auto* ownSetup = own->findChild<QPushButton*>(QStringLiteral("assistantSetup"));
    auto* ownStatus = own->findChild<QLabel*>(QStringLiteral("assistantConnectionState"));
    if (!ownSetup || !ownStatus) { fail(m_line, QStringLiteral("the dialog's setup controls missing")); return; }
    chooseAssistant(own.get(), mcp::AssistantClient::ClaudeCode);
    if (stateOf(ownStatus) != QStringLiteral("connected") || ownSetup->text() != QStringLiteral("Disconnect Claude Code")) {
      fail(m_line, QStringLiteral("Claude Code's Disconnect did not name it: ") + ownSetup->text()); return;
    }
    chooseAssistant(own.get(), mcp::AssistantClient::Other);
    if (stateOf(ownStatus) != QStringLiteral("connected") || actionOf(ownSetup) != QStringLiteral("disconnect") ||
        ownSetup->text() != QStringLiteral("Disconnect example-client")) {
      fail(m_line, QStringLiteral("Other's Disconnect did not name its client: ") + ownSetup->text()); return;
    }
    ownSetup->click();
    if (connected->size() != 1 || connected->first().name != QStringLiteral("claude-code") ||
        actionOf(ownSetup) == QStringLiteral("disconnect")) {
      fail(m_line, QStringLiteral("Other's Disconnect did not end only its own client")); return;
    }
    // Claude Code let go while idle (mitcad#6605): the line says that it
    // connects again by itself, not how to reconnect it, and offers nothing.
    mcp::ConnectAssistantDialog::Host idleHost{[] { return QList<mcp::ConnectedAgent>(); }, {}, work,
        [] { return QStringList{QStringLiteral("claude-code")}; }, [] { return QStringList{QStringLiteral("claude-code")}; }};
    std::unique_ptr<mcp::ConnectAssistantDialog> idle(new mcp::ConnectAssistantDialog(std::move(idleHost)));
    auto* idleSetup = idle->findChild<QPushButton*>(QStringLiteral("assistantSetup"));
    auto* idleStatus = idle->findChild<QLabel*>(QStringLiteral("assistantConnectionState"));
    if (!idleSetup || !idleStatus) { fail(m_line, QStringLiteral("the dialog's setup controls missing")); return; }
    chooseAssistant(idle.get(), mcp::AssistantClient::ClaudeCode);
    if (stateOf(idleStatus) != QStringLiteral("released") || !actionOf(idleSetup).isEmpty() ||
        idleStatus->text() != QStringLiteral("Claude Code is idle and connects again by itself when it uses MitCad")) {
      fail(m_line, QStringLiteral("a Claude Code let go while idle was not said to connect by itself: ") +
                       idleStatus->text());
      return;
    }
    chooseAssistant(idle.get(), mcp::AssistantClient::Other); // the choice kept, as before
  } else {
    fail(m_line, QStringLiteral("unknown assistant setup test mode")); return;
  }
  qInfo().noquote() << QStringLiteral("Assistant setup UI: %1").arg(mode);
}

// Korean in the chat panel (mitcad#4011, tools/ui-chat-hangul-test.py).
namespace {

// The characters of `text` that `font` and Qt's font fallback draw with no
// glyph (the missing glyph, index 0), as U+XXXX, each once; spaces, control
// and format characters and the object replacement character (a notice's
// inline icon in its plain text) are not looked at. Each character is laid
// out alone, as the fallback chooses a font for it.
QJsonArray missingGlyphs(const QString& text, const QFont& font) {
  QJsonArray missing;
  QSet<uint> seen;
  const QList<uint> characters = text.toUcs4();
  for (const uint code : characters) {
    const char32_t c = static_cast<char32_t>(code);
    const QChar::Category category = QChar::category(c);
    if (QChar::isSpace(c) || category == QChar::Other_Control || category == QChar::Other_Format ||
        code == static_cast<uint>(QChar::ObjectReplacementCharacter) || seen.contains(code)) {
      continue;
    }
    seen.insert(code);
    QTextLayout layout(QString::fromUcs4(&c, 1), font);
    layout.beginLayout();
    layout.createLine();
    layout.endLayout();
    bool drawn = false;
    bool blank = false;
    for (const QGlyphRun& run : layout.glyphRuns()) {
      for (const quint32 glyph : run.glyphIndexes()) {
        drawn = true;
        blank = blank || glyph == 0;
      }
    }
    if (!drawn || blank) {
      missing.append(QStringLiteral("U+%1").arg(code, 4, 16, QLatin1Char('0')).toUpper());
    }
  }
  return missing;
}

// What a chat row shows: a Markdown answer as its document reads, rich text
// (a problem notice) as its plain text, plain text as it is.
QString shownText(const QLabel* label) {
  if (label->textFormat() == Qt::MarkdownText) {
    QTextDocument document;
    document.setMarkdown(label->text());
    return document.toPlainText();
  }
  if (label->textFormat() == Qt::RichText) {
    QTextDocument document;
    document.setHtml(label->text());
    return document.toPlainText();
  }
  return label->text();
}

// chat-rows PATH: the shown chat panel's rows of messages, answers, notices
// and approval cards, in their order, one JSON object a line in UTF-8:
// `row` (its object name), `text` (the label's text as it was given),
// `shown` (as it reads) and `missing_glyphs` (missingGlyphs of `shown` in
// the label's font). Empty when it is fine, else what is wrong.
QString writeChatRows(const QString& path, int* count) {
  QWidget* panel = nullptr;
  const QWidgetList widgets = QApplication::allWidgets();
  for (QWidget* widget : widgets) {
    if (widget->objectName() == QLatin1String("chatPanel") && widget->isVisible()) {
      panel = widget;
      break;
    }
  }
  if (panel == nullptr) {
    return QStringLiteral("no chat panel is shown");
  }
  // A streamed answer's last pieces as the panel's render timer draws them
  // a moment later (mitcad#6038: the test waited 500 ms for it).
  if (auto* chat = qobject_cast<agent::ChatPanel*>(panel)) {
    chat->drawPendingRows();
  }
  static const QStringList kRows{QStringLiteral("chatUser"), QStringLiteral("chatAnswer"), QStringLiteral("chatNotice"),
                                 QStringLiteral("chatApprovalText")};
  QByteArray lines;
  *count = 0;
  const QList<QLabel*> labels = panel->findChildren<QLabel*>();
  for (const QLabel* label : labels) {
    if (!kRows.contains(label->objectName()) || !label->isVisibleTo(panel)) {
      continue;
    }
    const QString shown = shownText(label);
    const QJsonObject row{{QStringLiteral("row"), label->objectName()},
                          {QStringLiteral("text"), label->text()},
                          {QStringLiteral("shown"), shown},
                          {QStringLiteral("missing_glyphs"), missingGlyphs(shown, label->font())}};
    lines += QJsonDocument(row).toJson(QJsonDocument::Compact) + '\n';
    ++*count;
  }
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(lines) != lines.size() || !file.commit()) {
    return QStringLiteral("the chat rows could not be written to %1").arg(QDir::toNativeSeparators(path));
  }
  return QString();
}

// input-method COMMIT PREEDIT: what a system input method (a Korean one
// composing a syllable from its jamo) gives the focused field: COMMIT
// written into it, PREEDIT shown as the text being composed after it
// (underlined, the cursor at its end); either may be ''. Empty when it was
// given, else what is wrong.
QString sendInputMethod(const QString& commit, const QString& preedit) {
  QWidget* target = QApplication::focusWidget();
  if (target == nullptr || !target->testAttribute(Qt::WA_InputMethodEnabled)) {
    return QStringLiteral("no field that takes an input method has the focus");
  }
  QList<QInputMethodEvent::Attribute> attributes;
  if (!preedit.isEmpty()) {
    QTextCharFormat composing;
    composing.setFontUnderline(true);
    attributes << QInputMethodEvent::Attribute(QInputMethodEvent::TextFormat, 0, static_cast<int>(preedit.size()),
                                               composing);
  }
  attributes << QInputMethodEvent::Attribute(QInputMethodEvent::Cursor, static_cast<int>(preedit.size()), 1);
  QInputMethodEvent event(preedit, attributes);
  event.setCommitString(commit);
  QCoreApplication::sendEvent(target, &event);
  qInfo().noquote() << QStringLiteral("TestDriver: input method committed '%1', composing '%2' in %3")
                           .arg(commit, preedit, target->objectName());
  return QString();
}

} // namespace

// This file's steps (mitcad#2173): their specs and their chain.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    {"expect-assistant-setup", 1, 1, TestDriver::kIdle},
    {"agent-menu", 2, 2, TestDriver::kIdle},
    // Korean in the chat panel (mitcad#4011).
    {"chat-rows", 1, 1, TestDriver::kIdle},
    {"input-method", 2, 2, TestDriver::kInputOfTarget},
};

} // namespace

const TestDriver::StepArea TestDriver::kAssistantSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runAssistantStep};

void TestDriver::runAssistantStep(const QString& name, const QStringList& a, int line) {
  if (name == QLatin1String("expect-assistant-setup")) {
    testAssistantSetup(a.at(0));
  } else if (name == QLatin1String("agent-menu")) {
    agentMenuChoice(a.at(0), a.at(1));
  } else if (name == QLatin1String("chat-rows")) {
    int count = 0;
    const QString problem = writeChatRows(a.at(0), &count);
    if (!problem.isEmpty()) {
      fail(line, problem);
      return;
    }
    qInfo().noquote() << QStringLiteral("TestDriver: %1 chat rows written").arg(count);
  } else if (name == QLatin1String("input-method")) {
    const QString problem = sendInputMethod(a.at(0), a.at(1));
    if (!problem.isEmpty()) {
      fail(line, problem);
    }
  }
}

} // namespace mitcad
