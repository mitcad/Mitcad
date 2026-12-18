// SPDX-License-Identifier: MIT
#include "DesignFileWatch.hpp"

#include <optional>
#include <utility>

#include <QDebug>
#include <QtLogging>

#include "FileWorker.hpp"
#include "LinkWatcher.hpp"

namespace mitcad {
namespace {

// After a file that changed while it was read (a slow copy over it).
constexpr int kAgainMs = 1000;

} // namespace

DesignFileWatch::DesignFileWatch(std::function<QString()> base, int pollMs, QObject* parent)
    : QObject(parent), m_base(std::move(base)) {
  m_watcher = new LinkWatcher(this, QStringLiteral("Design file"));
  connect(m_watcher, &LinkWatcher::changed, this, [this] { look(true); });
  m_poll.setInterval(pollMs);
  connect(&m_poll, &QTimer::timeout, this, [this] { look(false); });
  m_again.setSingleShot(true);
  m_again.setInterval(kAgainMs);
  connect(&m_again, &QTimer::timeout, this, [this] { look(true); });
}

DesignFileWatch::~DesignFileWatch() { dropReading(); }

void DesignFileWatch::watch(const QString& path, bool known) {
  dropReading();
  if (path != m_path) {
    m_told.reset();
    m_stamp = FileStamp();
  }
  m_path = path;
  m_known = known;
  if (path.isEmpty()) {
    m_poll.stop();
    m_again.stop();
    m_watcher->setFiles({});
    return;
  }
  m_watcher->setFiles({path});
  m_poll.start();
  // A change made while the design was being computed, or before the watch
  // began; after a save, that the file is what was written.
  look(true);
}

void DesignFileWatch::baseChanged() {
  dropReading();
  m_told.reset();
}

void DesignFileWatch::stopReading() {
  const bool reading = m_reading;
  dropReading();
  if (reading) {
    FileWorker::digests().finish(1000);
  }
}

void DesignFileWatch::dropReading() {
  ++m_generation;
  m_reading = false;
  m_readAgain = false;
  if (m_canceled) {
    m_canceled->store(true);
    m_canceled.reset();
  }
}

void DesignFileWatch::look(bool touched) {
  if (m_path.isEmpty()) {
    return;
  }
  if (m_reading) {
    m_readAgain = m_readAgain || touched;
    return;
  }
  m_reading = true;
  m_canceled = std::make_shared<std::atomic_bool>(false);
  FileWorker::digests().run(
      this,
      [path = m_path, touched, last = m_stamp, canceled = m_canceled] {
        Reading reading;
        reading.stamp = stampOfFile(path);
        if (!reading.stamp.isValid() || (!touched && reading.stamp == last)) {
          return reading;
        }
        reading.digest = digestOfFile(path, [canceled] { return canceled->load(); }).value_or(QString());
        reading.steady = stampOfFile(path) == reading.stamp;
        return reading;
      },
      [this, generation = m_generation](const Reading& reading) {
        if (generation != m_generation) {
          return;
        }
        m_reading = false;
        m_canceled.reset();
        const bool again = std::exchange(m_readAgain, false);
        read(reading);
        // read()'s answer may have changed what is watched.
        if (again && generation == m_generation) {
          look(true);
        }
      });
}

void DesignFileWatch::read(const Reading& reading) {
  if (reading.digest.isEmpty()) {
    return;
  }
  if (!reading.steady) {
    m_again.start();
    return;
  }
  m_stamp = reading.stamp;
  if (std::exchange(m_known, false)) {
    m_told.know(reading.digest);
    return;
  }
  if (m_told.tell(reading.digest, m_base())) {
    qInfo().noquote() << QStringLiteral("Design changed outside this window: %1").arg(m_path);
    emit changedOnDisk(m_path);
  }
}

} // namespace mitcad
