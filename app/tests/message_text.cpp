// SPDX-License-Identifier: MIT
// What Copy Message, Copy All Messages and Copy File Path put on the
// clipboard (mitcad#7827, GitHub mitcad/Mitcad#2081): the level's word and
// the whole text, how often it came and that it was put right; one line a
// message with its time; the files as paths of their own.
#include "UnitTests.hpp"
#include "files/IamMissingFiles.hpp"
#include "framework/MessageLog.hpp"
#include "framework/MessageText.hpp"

#include <cstdio>

#include <QDate>
#include <QDateTime>
#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTime>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "message_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void copiedTextTests() {
  const QDateTime at(QDate(2026, 12, 29), QTime(9, 5, 7));
  const QString subject = QStringLiteral("feature/F2");
  // Two spaces of a file's name, and a line break of the message.
  const QString text = QStringLiteral("Could not read a  b.mitcad:\nit is not there");
  MessageLog log;
  log.add(text, NoticeLevel::Error, QString(), at, QString(), QString(), subject);
  log.add(text, NoticeLevel::Error, QString(), at, QString(), QString(), subject);
  log.resolve(subject);
  log.add(QStringLiteral("Saved."), NoticeLevel::Information, QString(), at);
  const MessageEntry& saved = log.entries().at(0);
  const MessageEntry& error = log.entries().at(1);
  const QString word = noticeLevelWord(NoticeLevel::Error);
  const QString times = QStringLiteral(" (") + QChar(0x00D7) + QStringLiteral("2) (put right)");
  CHECK(messageWholeText(error) == word + QStringLiteral(": ") + text + times);
  CHECK(messageWholeText(saved) == QStringLiteral("Saved."));
  // One line each: only the line break gives way.
  const QString all = messageTimeText(saved) + QStringLiteral("   Saved.\n") + messageTimeText(error) +
                      QStringLiteral("   ") + word +
                      QStringLiteral(": Could not read a  b.mitcad: it is not there") + times;
  CHECK(messagesText({saved, error}) == all);
}

QJsonObject importedFile(const QString& saved, const QString& foundBy) {
  return QJsonObject{{QStringLiteral("saved"), saved}, {QStringLiteral("found_by"), foundBy}};
}

void fileTests() {
  // An assembly's files not found: absolute where it was saved, on whatever
  // system, as saved; a relative one from the assembly's folder.
  const QString pin = QStringLiteral("C:\\Parts\\pin.ipt");
  const QJsonObject report{
      {QStringLiteral("files"),
       QJsonArray{importedFile(pin, QStringLiteral("missing")),
                  importedFile(QStringLiteral("here.ipt"), QStringLiteral("path")),
                  importedFile(QStringLiteral("sub\\cap.ipt"), QStringLiteral("missing"))}}};
  const QString folder = QDir::temp().absolutePath();
  const QStringList paths = missingFilePaths(report, folder);
  const QStringList expected{pin, QDir(folder).filePath(QStringLiteral("sub/cap.ipt"))};
  CHECK(paths == expected);

  // The message's own, the newest one's when it is said again.
  MessageLog log;
  const auto say = [&log](const QStringList& files) {
    log.add(QStringLiteral("2 files not found"), NoticeLevel::Warning, QString(), QDateTime(), QString(), QString(),
            QString(), QJsonArray(), MessageDetails(), false, false, files);
  };
  say(QStringList{QStringLiteral("/old")});
  say(expected);
  const QString copied =
      QDir::toNativeSeparators(expected.at(0)) + QLatin1Char('\n') + QDir::toNativeSeparators(expected.at(1));
  CHECK(messageFilesText(log.entries().front()) == copied);
}

} // namespace

int messageTextTests() {
  failures = 0;
  copiedTextTests();
  fileTests();
  return failures;
}

MITCAD_UNIT_TEST(messageTextTests);
