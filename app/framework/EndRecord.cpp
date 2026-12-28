// SPDX-License-Identifier: MIT
#include "EndRecord.hpp"

#include <QHash>
#include <QRegularExpression>
#include <QStringList>
#include <QXmlStreamReader>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <winevt.h> // after windows.h

#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QFileInfo>
#include <QThreadPool>
#include <QtLogging>
#endif

namespace mitcad::end_record {
namespace {

const QString kCrashProvider = QStringLiteral("Application Error");
const QString kHangProvider = QStringLiteral("Application Hang");
constexpr int kCrashEvent = 1000;
constexpr int kHangEvent = 1002;

// "0x63ec" and "63ec" alike.
QString digits(const QString& hexadecimal) {
  const QString text = hexadecimal.trimmed().toLower();
  return text.startsWith(QStringLiteral("0x")) ? text.mid(2) : text;
}

QString withPrefix(const QString& hexadecimal) {
  const QString text = digits(hexadecimal);
  return text.isEmpty() ? QString() : QStringLiteral("0x") + text;
}

QString timeText(const QDateTime& time) {
  return time.toLocalTime().toString(QStringLiteral("yyyy-MM-dd HH:mm:ss"));
}

} // namespace

std::optional<Event> parseEvent(const QString& xml) {
  QXmlStreamReader reader(xml);
  QString provider;
  int id = 0;
  QDateTime time;
  QStringList data;
  QHash<QString, QString> named;
  while (!reader.atEnd()) {
    if (reader.readNext() != QXmlStreamReader::StartElement) {
      continue;
    }
    const QStringView element = reader.name();
    if (element == QLatin1String("Provider")) {
      provider = reader.attributes().value(QLatin1String("Name")).toString();
    } else if (element == QLatin1String("TimeCreated")) {
      // Windows writes seven digits of the second, "10:59:34.1234567Z".
      static const QRegularExpression finer(QStringLiteral("(\\.\\d{3})\\d+"));
      QString text = reader.attributes().value(QLatin1String("SystemTime")).toString();
      time = QDateTime::fromString(text.replace(finer, QStringLiteral("\\1")), Qt::ISODateWithMs);
    } else if (element == QLatin1String("EventID")) {
      id = reader.readElementText().toInt();
    } else if (element == QLatin1String("Data")) {
      const QString name = reader.attributes().value(QLatin1String("Name")).toString();
      const QString value = reader.readElementText().trimmed();
      data << value;
      if (!name.isEmpty()) {
        named.insert(name, value);
      }
    }
  }
  Event event;
  event.hang = provider == kHangProvider && id == kHangEvent;
  if (reader.hasError() || (!event.hang && !(provider == kCrashProvider && id == kCrashEvent))) {
    return std::nullopt;
  }
  const auto value = [&](const char* name, qsizetype index) {
    const QString key = QString::fromLatin1(name);
    return named.contains(key) ? named.value(key) : data.value(index);
  };
  event.program = value("AppName", 0);
  bool read = false;
  event.pid = digits(value("ProcessId", event.hang ? 2 : 8)).toLongLong(&read, 16);
  if (!read) {
    return std::nullopt;
  }
  if (!event.hang) {
    event.module = value("ModuleName", 3);
    event.code = withPrefix(value("ExceptionCode", 6));
    event.offset = withPrefix(value("FaultingOffset", 7));
  }
  event.time = time;
  return event;
}

QString eventQuery(const QDateTime& from) {
  return QStringLiteral("*[System[Provider[@Name='%1' or @Name='%2'] and TimeCreated[@SystemTime>='%3']]]")
      .arg(kCrashProvider, kHangProvider, from.toUTC().toString(Qt::ISODateWithMs));
}

QString describe(const QString& session, qint64 pid, const QString& program, const QDateTime& lastLine,
                 const Known& known) {
  const QString start = QStringLiteral("How %1 ended: ").arg(session);
  // The oldest of the process's id: a later one may be another process's.
  const Event* found = nullptr;
  for (const Event& event : known.events) {
    if (event.pid == pid && event.program.compare(program, Qt::CaseInsensitive) == 0) {
      found = &event;
    }
  }
  if (found != nullptr && found->hang) {
    return start + QStringLiteral("it did not answer and was closed, which Windows recorded at %1").arg(timeText(found->time));
  }
  if (found != nullptr) {
    return start + QStringLiteral("a crash (exception %1 in %2 at %3), which Windows recorded at %4")
                       .arg(found->code, found->module, found->offset, timeText(found->time));
  }
  if (!known.unreadable.isEmpty()) {
    return start + QStringLiteral("nothing is known (Windows' application log cannot be read: %1)").arg(known.unreadable);
  }
  const QString none = QStringLiteral("nothing is known: Windows recorded neither a crash nor a hang of it");
  if (known.systemStart.isValid() && lastLine.isValid() && known.systemStart > lastLine) {
    return start + none + QStringLiteral("; its log's last line is of %1, and Windows started again at %2")
                              .arg(timeText(lastLine), timeText(known.systemStart));
  }
  return start + none + QStringLiteral(", as when the task manager or another program ends a process");
}

#ifdef _WIN32
namespace {

QString failed(const char* call, DWORD error) {
  return QStringLiteral("%1 failed (error %2)").arg(QLatin1String(call)).arg(static_cast<qulonglong>(error));
}

// The application log's functions, loaded here: only this rare case needs
// them, not every start.
class EventLog {
public:
  EventLog() : m_library(LoadLibraryExW(L"wevtapi.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32)) {
    if (m_library != nullptr) {
      query = function<decltype(&EvtQuery)>("EvtQuery");
      next = function<decltype(&EvtNext)>("EvtNext");
      render = function<decltype(&EvtRender)>("EvtRender");
      close = function<decltype(&EvtClose)>("EvtClose");
    }
  }
  ~EventLog() {
    if (m_library != nullptr) {
      FreeLibrary(m_library);
    }
  }
  EventLog(const EventLog&) = delete;
  EventLog& operator=(const EventLog&) = delete;

  bool ready() const { return query != nullptr && next != nullptr && render != nullptr && close != nullptr; }

  decltype(&EvtQuery) query = nullptr;
  decltype(&EvtNext) next = nullptr;
  decltype(&EvtRender) render = nullptr;
  decltype(&EvtClose) close = nullptr;

private:
  template <typename Function>
  Function function(const char* name) const {
    return reinterpret_cast<Function>(reinterpret_cast<void*>(GetProcAddress(m_library, name)));
  }

  HMODULE m_library = nullptr;
};

Known readKnown(const QDateTime& from) {
  Known known;
  known.systemStart = QDateTime::currentDateTime().addMSecs(-static_cast<qint64>(GetTickCount64()));
  const EventLog log;
  if (!log.ready()) {
    known.unreadable = QStringLiteral("wevtapi.dll cannot be loaded");
    return known;
  }
  const std::wstring query = eventQuery(from).toStdWString();
  const EVT_HANDLE results =
      log.query(nullptr, L"Application", query.c_str(), EvtQueryChannelPath | EvtQueryReverseDirection);
  if (results == nullptr) {
    known.unreadable = failed("EvtQuery", GetLastError());
    return known;
  }
  constexpr int kMost = 500; // other programs' events, on a machine where many crash
  std::vector<wchar_t> text;
  for (int i = 0; i < kMost; ++i) {
    EVT_HANDLE event = nullptr;
    DWORD got = 0;
    if (log.next(results, 1, &event, 5000, 0, &got) == FALSE || got == 0) {
      const DWORD error = GetLastError();
      if (error != ERROR_NO_MORE_ITEMS && known.events.isEmpty()) {
        known.unreadable = failed("EvtNext", error);
      }
      break;
    }
    // The sizes are in bytes.
    DWORD used = 0;
    DWORD properties = 0;
    log.render(nullptr, event, EvtRenderEventXml, 0, nullptr, &used, &properties);
    text.assign(used / sizeof(wchar_t) + 1, L'\0');
    if (log.render(nullptr, event, EvtRenderEventXml, static_cast<DWORD>(text.size() * sizeof(wchar_t)), text.data(),
                   &used, &properties) != FALSE) {
      text.back() = L'\0';
      if (const std::optional<Event> read = parseEvent(QString::fromWCharArray(text.data()))) {
        known.events << *read;
      }
    }
    log.close(event);
  }
  log.close(results);
  return known;
}

} // namespace
#endif

void logEndOf(const EndedSession& ended) {
#ifdef _WIN32
  if (ended.session.isEmpty() || !ended.dump.isEmpty()) {
    return;
  }
  const QString program = QFileInfo(QCoreApplication::applicationFilePath()).fileName();
  // The application waits for the pool's threads before it is gone.
  QThreadPool::globalInstance()->start([ended, program] {
    const QDateTime started = QDateTime::fromString(
        parseSessionLogName(ended.session + QStringLiteral(".log")).time, QStringLiteral("yyyyMMdd-HHmmss"));
    const QFileInfo log(ended.log);
    const QDateTime lastLine = ended.log.isEmpty() ? QDateTime() : log.lastModified();
    // The whole last day without a start time in the name.
    const QDateTime from = started.isValid() ? started : QDateTime::currentDateTime().addDays(-1);
    qInfo().noquote() << describe(ended.session, ended.pid, program, lastLine, readKnown(from));
  });
#else
  (void)ended;
#endif
}

} // namespace mitcad::end_record
