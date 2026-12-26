// SPDX-License-Identifier: MIT
#include "files/FileOpenFilter.hpp"

#include "framework/DeliveryWait.hpp"
#include "framework/ModelBusyDrop.hpp"

#include <QEvent>
#include <QFileOpenEvent>
#include <QTimer>
#include <QUrl>
#include <QtLogging>

#include <utility>

namespace mitcad {

FileOpenFilter::FileOpenFilter(QObject* parent) : QObject(parent) {}

void FileOpenFilter::setHandler(std::function<void(const QString&)> handler) {
  m_handler = std::move(handler);
  schedule();
}

void FileOpenFilter::setBusy(std::function<bool()> busy) {
  m_busy = std::move(busy);
}

bool FileOpenFilter::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() != QEvent::FileOpen) {
    return QObject::eventFilter(watched, event);
  }
  const auto* open = static_cast<QFileOpenEvent*>(event);
  // A MitCad link (mitcad#2403, cloud/CloudLinks.hpp) goes to the handler
  // as its text, which hands it to the links' receiver; a URL of any other
  // kind is no file and of no use here.
  QString path = open->file();
  if (path.isEmpty() && open->url().isLocalFile()) {
    path = open->url().toLocalFile();
  }
  if (path.isEmpty() && open->url().scheme().compare(QStringLiteral("mitcad"), Qt::CaseInsensitive) == 0) {
    qDebug().noquote() << QStringLiteral("Link open event");
    m_received = true;
    m_pending << open->url().toString(QUrl::FullyEncoded);
    schedule();
    return true;
  }
  if (path.isEmpty()) {
    qDebug().noquote() << QStringLiteral("File open event ignored: %1").arg(open->url().toString());
    return true;
  }
  qDebug().noquote() << QStringLiteral("File open event: %1").arg(path);
  m_received = true;
  m_pending << path;
  schedule();
  return true;
}

void FileOpenFilter::schedule() {
  if (!m_handler || m_pending.isEmpty() || m_scheduled) {
    return;
  }
  m_scheduled = true;
  QTimer::singleShot(0, this, [this] { deliverNext(); });
}

void FileOpenFilter::deliverNext() {
  m_scheduled = false;
  if (!m_handler || m_pending.isEmpty()) {
    return;
  }
  if (deliveryWaits(this, m_busy, [this] { deliverNext(); })) {
    // A dialog waits for an answer, or a design is opening (mitcad#6763:
    // this timer also fires in the turns of the event loop that an open
    // lets happen): asked again then, the files kept in their order.
    m_scheduled = true;
    if (!m_waiting) {
      m_waiting = true;
      qDebug().noquote() << QStringLiteral("File open event waits: %1 to open").arg(m_pending.size());
    }
    return;
  }
  m_waiting = false;
  const QString path = m_pending.takeFirst();
  // Caught here: on macOS an exception does not pass through Qt's frames
  // to Application::notify (ModelBusyDrop.hpp).
  dropWhenModelBusy(QStringLiteral("a file or link the system opens"), [&] { m_handler(path); });
  // After the handler, so that what it queued for this file (an import's
  // start) comes before the next one. A file that arrives while the handler
  // runs a dialog's event loop schedules itself.
  schedule();
}

} // namespace mitcad
