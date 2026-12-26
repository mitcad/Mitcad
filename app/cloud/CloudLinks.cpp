// SPDX-License-Identifier: MIT
#include "CloudLinks.hpp"

#include <memory>
#include <utility>

#include <QCheckBox>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLocalServer>
#include <QLocalSocket>
#include <QPushButton>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/BackgroundCheck.hpp"
#include "../framework/DeliveryWait.hpp"
#include "../framework/ModelBusyDrop.hpp"
#include "../framework/Theme.hpp"
#include "../framework/TrialIdentity.hpp"
#include "CloudLinkData.hpp"
#include "LinkScheme.hpp"

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <unistd.h>
#endif

namespace mitcad {
namespace {

LinkReceiver* theReceiver = nullptr;

// A socket file of another user is never used (a link never goes to it,
// and it is never replaced). Windows' pipes carry their access list.
bool ownedByAnother(const QString& name) {
#ifdef Q_OS_WIN
  Q_UNUSED(name);
  return false;
#else
  const QFileInfo info(name);
  return info.exists() && info.ownerId() != static_cast<uint>(::getuid());
#endif
}

} // namespace

QString LinkReceiver::sourceName(Source source) {
  switch (source) {
  case Source::Argument:
    return QStringLiteral("argument");
  case Source::Forwarded:
    return QStringLiteral("another start");
  case Source::System:
    return QStringLiteral("system");
  case Source::Test:
    return QStringLiteral("test");
  }
  return QString();
}

LinkReceiver::LinkReceiver(QObject* parent) : QObject(parent) {
  if (theReceiver == nullptr) {
    theReceiver = this;
  }
}

LinkReceiver::~LinkReceiver() {
  if (m_server != nullptr) {
    m_server->close();
  }
  if (theReceiver == this) {
    theReceiver = nullptr;
  }
}

LinkReceiver* LinkReceiver::instance() { return theReceiver; }

bool LinkReceiver::listen() {
  const QString name = links::socketName();
  if (ownedByAnother(name)) {
    qWarning().noquote() << QStringLiteral("Links: not listening: the socket belongs to another user");
    return false;
  }
  {
    // Someone listens already: another MitCad of the same settings.
    QLocalSocket probe;
    probe.connectToServer(name);
    if (probe.waitForConnected(300)) {
      probe.disconnectFromServer();
      qInfo().noquote() << QStringLiteral("Links: another MitCad takes the links");
      return false;
    }
  }
  // A socket file an ended MitCad left behind.
  QLocalServer::removeServer(name);
  m_server = new QLocalServer(this);
  // Only this user may connect (the file's or pipe's access).
  m_server->setSocketOptions(QLocalServer::UserAccessOption);
  m_server->setMaxPendingConnections(4);
  if (!m_server->listen(name)) {
    qWarning().noquote() << QStringLiteral("Links: not listening: %1").arg(m_server->errorString());
    delete m_server;
    m_server = nullptr;
    return false;
  }
  connect(m_server, &QLocalServer::newConnection, this, &LinkReceiver::accept);
  qInfo().noquote() << QStringLiteral("Links: listening for the links of later starts");
  return true;
}

void LinkReceiver::accept() {
  while (m_server != nullptr && m_server->hasPendingConnections()) {
    QLocalSocket* socket = m_server->nextPendingConnection();
    if (socket == nullptr) {
      break;
    }
    auto buffer = std::make_shared<QByteArray>();
    auto done = std::make_shared<bool>(false);
    auto* timer = new QTimer(socket);
    timer->setSingleShot(true);
    const auto finish = [socket, done](const QByteArray& answer, const QString& refused) {
      if (*done) {
        return;
      }
      *done = true;
      if (!refused.isEmpty()) {
        qWarning().noquote() << QStringLiteral("Links: a later start's link refused (%1)").arg(refused);
      }
      socket->write(answer);
      socket->flush();
      socket->disconnectFromServer();
    };
    connect(timer, &QTimer::timeout, socket, [finish] { finish(QByteArrayLiteral("refused\n"), QStringLiteral("timed out")); });
    connect(socket, &QLocalSocket::disconnected, socket, &QObject::deleteLater);
    connect(socket, &QLocalSocket::readyRead, this, [this, socket, buffer, done, finish] {
      if (*done) {
        // One link per connection: whatever follows is not read.
        socket->readAll();
        return;
      }
      // Never more than one byte over the limit is kept.
      *buffer += socket->read(links::kMaxForwardedBytes + 2 - buffer->size());
      const links::Received received = links::readForwarded(*buffer);
      switch (received.state) {
      case links::Received::State::Waiting:
        return;
      case links::Received::State::TooLong:
        finish(QByteArrayLiteral("refused\n"), QStringLiteral("too long"));
        return;
      case links::Received::State::NotText:
        finish(QByteArrayLiteral("refused\n"), QStringLiteral("not text"));
        return;
      case links::Received::State::Link:
        finish(QByteArrayLiteral("ok\n"), QString());
        deliver(received.link, Source::Forwarded);
        return;
      }
    });
    timer->start(links::kForwardTimeoutMs);
  }
}

void LinkReceiver::deliver(const QString& link, Source source) {
  m_pending.append({link, source});
  schedule();
}

void LinkReceiver::setHandler(std::function<void(const QString&, Source)> handler) {
  m_handler = std::move(handler);
  schedule();
}

void LinkReceiver::setBusy(std::function<bool()> busy) {
  m_busy = std::move(busy);
}

void LinkReceiver::schedule() {
  if (!m_handler || m_pending.isEmpty() || m_scheduled) {
    return;
  }
  m_scheduled = true;
  QTimer::singleShot(0, this, [this] { deliverNext(); });
}

void LinkReceiver::deliverNext() {
  m_scheduled = false;
  if (!m_handler || m_pending.isEmpty()) {
    return;
  }
  if (deliveryWaits(this, m_busy, [this] { deliverNext(); })) {
    // A dialog waits for an answer (another link's question too), or a
    // design is opening (mitcad#6763).
    m_scheduled = true;
    return;
  }
  const Pending next = m_pending.takeFirst();
  schedule();
  dropWhenModelBusy(QStringLiteral("a link to open"), [&] { m_handler(next.link, next.source); });
}

bool forwardLink(const QString& link, QString* why) {
  const QString name = links::socketName();
  if (ownedByAnother(name)) {
    if (why != nullptr) {
      *why = QStringLiteral("the socket belongs to another user");
    }
    return false;
  }
  QLocalSocket socket;
  socket.connectToServer(name);
  if (!socket.waitForConnected(1000)) {
    return false; // no MitCad runs
  }
#ifdef Q_OS_WIN
  // The running MitCad may come to the front: this start was the one the
  // system let do so (started from the browser the person clicked in).
  AllowSetForegroundWindow(ASFW_ANY);
#endif
  // The link alone, on one line; one byte over the limit at most, which
  // the running MitCad refuses.
  QByteArray bytes = link.toUtf8().left(links::kMaxForwardedBytes + 1);
  bytes.append('\n');
  socket.write(bytes);
  QElapsedTimer clock;
  clock.start();
  while (socket.bytesToWrite() > 0 && clock.elapsed() < links::kForwardTimeoutMs) {
    socket.waitForBytesWritten(100);
  }
  while (!socket.canReadLine() && clock.elapsed() < links::kForwardTimeoutMs &&
         socket.state() == QLocalSocket::ConnectedState) {
    socket.waitForReadyRead(100);
  }
  const QByteArray answer = socket.readLine().trimmed();
  socket.disconnectFromServer();
  if (answer == "ok" || answer == "refused") {
    // Taken; a refused one is said in the running MitCad.
    qInfo().noquote() << QStringLiteral("Links: forwarded to the running MitCad");
    return true;
  }
  if (why != nullptr) {
    *why = QStringLiteral("the running MitCad did not answer");
  }
  return false;
}

LinkPreferencesBox::LinkPreferencesBox(QWidget* parent) : QGroupBox(tr("Links"), parent) {
  auto* layout = new QVBoxLayout(this);
  m_open = new QCheckBox(tr("&Open MitCad Cloud links"));
  m_open->setObjectName(QStringLiteral("preferencesLinksCloud"));
  m_open->setToolTip(tr("Opens the projects and designs that Open in MitCad links on MitCad Cloud name"));
  layout->addWidget(m_open);
  m_ask = new QCheckBox(tr("&Ask before opening a MitCad Cloud link"));
  m_ask->setObjectName(QStringLiteral("preferencesLinksAsk"));
  m_ask->setToolTip(tr("Asks before anything a link names is fetched"));
  layout->addWidget(m_ask);
  auto* note = new QLabel(tr("A link opens only while MitCad Cloud is on, and only from the MitCad Cloud service "
                             "set in Preferences › MitCad Cloud. It never changes a setting or runs a command."));
  note->setWordWrap(true);
  // A platform's placeholder text can be under 4.5:1 (mitcad#6413).
  setRoleStyleSheet(note, ColorRole::TextSecondary);
  layout->addWidget(note);
  // Where the links open (mitcad#2450): checked as the page shows.
  m_scheme = new QLabel;
  m_scheme->setObjectName(QStringLiteral("preferencesLinksScheme"));
  m_scheme->setWordWrap(true);
  layout->addWidget(m_scheme);
  m_register = new QPushButton(tr("&Make This MitCad Open Links"));
  m_register->setObjectName(QStringLiteral("preferencesLinksRegister"));
  m_register->setToolTip(tr("Makes this MitCad open MitCad Cloud links, for your user account only"));
  m_register->setAutoDefault(false); // Return keeps taking OK
  auto* row = new QHBoxLayout;
  row->addWidget(m_register);
  row->addStretch(1);
  layout->addLayout(row);
  // The links stay the release's: a trial never registers for them
  // (mitcad#5973).
  m_register->setVisible(!trialIdentity());
  refresh();
  connect(m_open, &QCheckBox::toggled, this, [this](bool on) {
    links::setCloudLinksOn(on);
    qInfo().noquote() << QStringLiteral("Preferences: MitCad Cloud links %1").arg(on ? QStringLiteral("on")
                                                                                       : QStringLiteral("off"));
    m_ask->setEnabled(on);
    emit changed();
  });
  connect(m_register, &QPushButton::clicked, this, [this] {
    qInfo().noquote() << QStringLiteral("Preferences: make this MitCad open links");
    links::SchemeFailure failure = links::SchemeFailure::Refused;
    const bool done = links::registerLinkScheme(links::schemeLocation(), &failure);
    showScheme(true); // registering ran on the UI thread too: the new state at once
    emit schemeMessage(done ? links::registeredText() : links::registerFailedText(failure), !done);
  });
  connect(m_ask, &QCheckBox::toggled, this, [this](bool ask) {
    links::setCloudLinksAsk(ask);
    qInfo().noquote() << QStringLiteral("Preferences: ask before opening links %1")
                             .arg(ask ? QStringLiteral("on") : QStringLiteral("off"));
    emit changed();
  });
}

void LinkPreferencesBox::refresh() {
  const QSignalBlocker openBlocker(m_open);
  const QSignalBlocker askBlocker(m_ask);
  m_open->setChecked(links::cloudLinksOn());
  m_ask->setChecked(links::cloudLinksAsk());
  m_ask->setEnabled(m_open->isChecked());
  if (m_schemeShown) {
    showScheme();
  }
}

void LinkPreferencesBox::showEvent(QShowEvent* event) {
  QGroupBox::showEvent(event);
  // Once per Preferences: the check may run a program (Linux).
  if (!m_schemeShown) {
    m_schemeShown = true;
    showScheme();
  }
}

void LinkPreferencesBox::showScheme(bool atOnce) {
  if (trialIdentity()) {
    m_scheme->setText(tr("MitCad Cloud links on web pages open the released MitCad, not this trial version."));
    return;
  }
  const int check = m_schemeChecks.start(); // an answer still on its way is dropped
  const links::SchemeLocation location = links::schemeLocation();
  if (atOnce || location.handler) {
    // macOS asks its system (or a test its stand-in) at once, as before.
    m_scheme->setText(links::schemeStatusText(links::linkSchemeState(location)));
    return;
  }
  // xdg-mime (Linux) or the registry (Windows) off the UI thread
  // (mitcad#5518): Preferences shows at once meanwhile.
  m_scheme->setText(tr("Looking…"));
  runBackgroundCheck(
      this, QStringLiteral("Preferences link check"), [location] { return links::checkLinkScheme(location); },
      [this, check](const links::SchemeCheck& answer) {
        if (m_schemeChecks.isLatest(check)) {
          m_scheme->setText(links::schemeStatusText(links::logLinkScheme(answer)));
        }
      });
}

} // namespace mitcad
