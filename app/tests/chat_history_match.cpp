// SPDX-License-Identifier: MIT
// A design's chat history when the design is moved, renamed or copied
// outside MitCad (mitcad#3206), with the chat logic's own decision
// (history_match through the bridge) and real files in a temporary folder:
// a saved design moved to another folder, renamed in place, and inside a
// project folder that was moved, finds its history and takes it along; a
// copy beside its original gets a copy of the history whose sessions do not
// resume, and later writes stay its own; the same path again is no copy; a
// former place that cannot be checked, two histories that fit, a changed
// file and an older history without a recorded place move nothing; Attach
// Conversation's detach and attach keep both conversations.
// In the bundle test_app_services (app.chat_history_match): it needs the
// Rust bridge, which test_app does not link.
#include "agent/ChatHistoryStore.hpp"
#include "agent/ChatLogic.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QTemporaryDir>
#include <QUuid>

#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "chat_history_match.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::agent::ChatHistoryStore;
using mitcad::agent::chatRequest;
using Action = ChatHistoryStore::Found::Action;

QJsonObject decide(const QJsonArray& candidates) {
  return chatRequest({{QStringLiteral("op"), QStringLiteral("history_match")},
                      {QStringLiteral("candidates"), candidates}});
}

QByteArray line(const QJsonObject& entry) {
  return chatRequest({{QStringLiteral("op"), QStringLiteral("history_entry")}, {QStringLiteral("entry"), entry}})
      .value(QStringLiteral("line"))
      .toString()
      .toUtf8();
}

QByteArray said(const QString& role, const QString& text, const QString& session) {
  return line({{QStringLiteral("role"), role},
               {QStringLiteral("text"), text},
               {QStringLiteral("agent"), QStringLiteral("claude")},
               {QStringLiteral("session"), session},
               {QStringLiteral("time"), QStringLiteral("2026-12-01T10:00:00Z")}});
}

// The notice the chat keeps after a copied history (ChatController).
QByteArray copyNoticeLine() {
  return line({{QStringLiteral("role"), QStringLiteral("notice")},
               {QStringLiteral("event"), QStringLiteral("new_session")},
               {QStringLiteral("text"), QStringLiteral("Copied.")}});
}

bool write(const QString& path, const QByteArray& content) {
  QDir().mkpath(QFileInfo(path).absolutePath());
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write(content) == content.size();
}

// A saved design with a conversation, as the chat leaves it: its file, its
// history and the index record of both.
QString savedDesign(const ChatHistoryStore& store, const QString& path, const QByteArray& content,
                    const QString& session) {
  write(path, content);
  store.append(path, said(QStringLiteral("user"), QStringLiteral("a 30 x 20 x 10 mm box"), session));
  store.append(path, said(QStringLiteral("assistant"), QStringLiteral("Added the box."), session));
  const QString digest = ChatHistoryStore::designDigest(path);
  store.record(path, digest);
  return digest;
}

QJsonObject sessions(const QByteArray& content) {
  return chatRequest({{QStringLiteral("op"), QStringLiteral("history_read")},
                      {QStringLiteral("content"), QString::fromUtf8(content)}})
      .value(QStringLiteral("sessions"))
      .toObject();
}

QString recordedPath(const ChatHistoryStore& store, const QString& designPath) {
  const QString key = ChatHistoryStore::keyFor(designPath);
  for (const ChatHistoryStore::Record& record : store.histories()) {
    if (record.key == key) {
      return record.path;
    }
  }
  return QString();
}

} // namespace

MITCAD_BUNDLED_TEST(chat_history_match) {
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QDir root(directory.path());
  const ChatHistoryStore store(root.filePath(QStringLiteral("chat")));
  const QByteArray kCopyNotice = copyNoticeLine();
  CHECK(!kCopyNotice.isEmpty());
  const auto at = [&root](const char* relative) {
    return QDir::cleanPath(root.filePath(QString::fromUtf8(relative)));
  };

  // A standalone design moved to another folder: its history follows it
  // and the index records the new place.
  const QString box = at("designs/box.mitcad");
  const QString digest = savedDesign(store, box, "{\"format\": \"mitcad\", \"box\": 1}", QStringLiteral("s1"));
  CHECK(!digest.isEmpty());
  const QString moved = at("archive/box.mitcad");
  QDir().mkpath(QFileInfo(moved).absolutePath());
  CHECK(QFile::rename(box, moved));
  CHECK(ChatHistoryStore::placeState(box, digest, moved) == QStringLiteral("gone"));
  ChatHistoryStore::Found found = store.find(moved, ChatHistoryStore::designDigest(moved), decide, kCopyNotice);
  CHECK(found.action == Action::Moved);
  CHECK(found.formerPath == box);
  CHECK(store.read(moved).contains("Added the box."));
  CHECK(!store.hasHistory(box));
  CHECK(recordedPath(store, moved) == moved);
  // Its agent session goes on.
  CHECK(sessions(store.read(moved)).value(QStringLiteral("claude")).toString() == QStringLiteral("s1"));

  // Opened at the same path again (another window): its own history, no
  // copy, nothing moves.
  found = store.find(moved, digest, decide, kCopyNotice);
  CHECK(found.action == Action::None);

  // Renamed in its folder.
  const QString renamed = at("archive/housing.mitcad");
  CHECK(QFile::rename(moved, renamed));
  found = store.find(renamed, digest, decide, kCopyNotice);
  CHECK(found.action == Action::Moved);
  CHECK(store.read(renamed).contains("a 30 x 20 x 10 mm box"));

  // A design in a project folder that was moved: its own folder is gone,
  // the folder above it is there and holds the moved project.
  const QString plate = at("projects/alpha/parts/plate.mitcad");
  const QString plateDigest = savedDesign(store, plate, "{\"format\": \"mitcad\", \"plate\": 1}", QStringLiteral("s2"));
  CHECK(QDir(at("projects")).rename(QStringLiteral("alpha"), QStringLiteral("beta")));
  const QString plateMoved = at("projects/beta/parts/plate.mitcad");
  CHECK(ChatHistoryStore::reachableFolder(QFileInfo(plate).absolutePath()));
  found = store.find(plateMoved, plateDigest, decide, kCopyNotice);
  CHECK(found.action == Action::Moved);
  CHECK(store.read(plateMoved).contains("Added the box."));

  // A copy beside its original: a copy of the history with a new session;
  // the original's history stays, and what is written next is the copy's.
  const QString copy = at("archive/housing copy.mitcad");
  CHECK(QFile::copy(renamed, copy));
  CHECK(ChatHistoryStore::placeState(renamed, digest, copy) == QStringLiteral("same"));
  found = store.find(copy, ChatHistoryStore::designDigest(copy), decide, kCopyNotice);
  CHECK(found.action == Action::Copied);
  CHECK(found.formerPath == renamed);
  const QByteArray original = store.read(renamed);
  CHECK(store.read(copy).startsWith(original));
  CHECK(store.read(copy).endsWith(kCopyNotice));
  CHECK(sessions(store.read(copy)).isEmpty());
  CHECK(sessions(original).value(QStringLiteral("claude")).toString() == QStringLiteral("s1"));
  CHECK(store.append(copy, said(QStringLiteral("user"), QStringLiteral("make it taller"), QStringLiteral("s3"))));
  CHECK(!store.read(renamed).contains("make it taller"));
  CHECK(sessions(store.read(copy)).value(QStringLiteral("claude")).toString() == QStringLiteral("s3"));
  CHECK(recordedPath(store, copy) == copy);

  // The copy then moved while its original stays: the copy's own history
  // follows it, the original's is not touched.
  const QString copyMoved = at("designs/housing copy.mitcad");
  CHECK(QFile::rename(copy, copyMoved));
  found = store.find(copyMoved, digest, decide, kCopyNotice);
  CHECK(found.action == Action::Moved);
  CHECK(store.read(copyMoved).contains("make it taller"));
  CHECK(store.read(renamed) == original);

  // A former place that cannot be checked (a drive or share not
  // connected: nothing above it is there but a root): nothing moves.
  const QString offline = QDir::cleanPath(QDir::rootPath() + QStringLiteral("mitcad-volume-") +
                                          QUuid::createUuid().toString(QUuid::Id128) + QStringLiteral("/d/gear.mitcad"));
  CHECK(!ChatHistoryStore::reachableFolder(QFileInfo(offline).absolutePath()));
  const QByteArray gear = "{\"format\": \"mitcad\", \"gear\": 1}";
  CHECK(store.append(offline, said(QStringLiteral("user"), QStringLiteral("a gear"), QStringLiteral("s4"))));
  const QString gearHere = at("designs/gear.mitcad");
  CHECK(write(gearHere, gear));
  const QString gearDigest = ChatHistoryStore::designDigest(gearHere);
  CHECK(store.record(offline, gearDigest));
  CHECK(ChatHistoryStore::placeState(offline, gearDigest, gearHere) == QStringLiteral("unreachable"));
  found = store.find(gearHere, gearDigest, decide, kCopyNotice);
  CHECK(found.action == Action::Ask);
  CHECK(found.keys == QStringList{ChatHistoryStore::keyFor(offline)});
  CHECK(!store.hasHistory(gearHere));
  CHECK(store.read(offline).contains("a gear"));

  // Two histories that fit, both gone from their places: ambiguous.
  const QByteArray bracket = "{\"format\": \"mitcad\", \"bracket\": 1}";
  const QString first = at("one/bracket.mitcad");
  const QString second = at("two/bracket.mitcad");
  const QString bracketDigest = savedDesign(store, first, bracket, QStringLiteral("s5"));
  savedDesign(store, second, bracket, QStringLiteral("s6"));
  const QString bracketHere = at("three/bracket.mitcad");
  CHECK(write(bracketHere, bracket));
  CHECK(QFile::remove(first) && QFile::remove(second));
  found = store.find(bracketHere, bracketDigest, decide, kCopyNotice);
  CHECK(found.action == Action::Ask);
  CHECK(found.keys.size() == 2);
  CHECK(!store.hasHistory(bracketHere) && store.hasHistory(first) && store.hasHistory(second));

  // A file changed since it was recorded (not this design's digest any
  // more): no candidate. An older history without a recorded place: none
  // either, but listed for Attach Conversation without a path.
  CHECK(store.find(bracketHere, QStringLiteral("0000"), decide, kCopyNotice).action == Action::None);
  const QString older = at("old/lid.mitcad");
  CHECK(store.append(older, said(QStringLiteral("user"), QStringLiteral("a lid"), QStringLiteral("s7"))));
  bool listed = false;
  for (const ChatHistoryStore::Record& record : store.histories()) {
    if (record.key == ChatHistoryStore::keyFor(older)) {
      listed = record.path.isEmpty() && !record.detached;
    }
  }
  CHECK(listed);

  // Attach Conversation: the design's own history is set aside (detached,
  // still listed), the chosen one becomes its history.
  const QString aside = store.detach(copyMoved);
  CHECK(!aside.isEmpty());
  CHECK(!store.hasHistory(copyMoved));
  CHECK(store.readKey(aside).contains("make it taller"));
  CHECK(store.moveKey(ChatHistoryStore::keyFor(older), copyMoved));
  CHECK(store.read(copyMoved).contains("a lid"));
  CHECK(!store.hasHistory(older));
  bool detachedListed = false;
  for (const ChatHistoryStore::Record& record : store.histories()) {
    if (record.key == aside) {
      detachedListed = record.detached && record.path == copyMoved;
    }
  }
  CHECK(detachedListed);
  // A detached history is never matched by digest.
  // (The original in its place is the one candidate: the opened file is a
  // copy of it.)
  found = store.find(at("elsewhere/housing copy.mitcad"), digest, decide, kCopyNotice);
  CHECK(found.action == Action::Copied);
  CHECK(found.key == ChatHistoryStore::keyFor(renamed));

  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("chat history match tests passed\n");
  return 0;
}
