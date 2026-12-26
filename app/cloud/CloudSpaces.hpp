// SPDX-License-Identifier: MIT
#pragma once

// MitCad Cloud's spaces for the window's Start page (mitcad#2336,
// SpaceData.hpp): the account's spaces with its plan, each group's top
// level and the folders opened, and the changes made from the Start page
// (rename, move, New Folder, delete, Make Private and Make Public, Undo of
// the last move, rename or delete (a delete goes to the service's trash
// and Undo restores it, mitcad#2386), a new project, Open, Download a Copy, Move to
// MitCad Cloud), each a core command on a thread of its own (the window's
// CloudController runs it: its sign-in kept, an ended sign-in shown), the
// answer read on the UI thread.
//
// Hundreds of projects stay quick: the spaces and each group's top level
// are fetched once per show of the Start page (load), a folder's contents
// when it is first opened (fill); a change updates what was fetched from
// its own answer, without fetching again. While MitCad Cloud is off, or
// connected without an account, nothing is sent and nothing is kept.
//
// Logs "Cloud spaces: …" for the UI tests (never an id, an address or a
// token): "Cloud spaces: loaded, plan community, 2 spaces", "Cloud spaces:
// filled Workshop (1)", "Cloud spaces: folder made Garden in My public
// projects", "Cloud spaces: renamed Garden to Garden shed", "Cloud spaces:
// moved Lamp shade to Garden shed", "Cloud spaces: undone: Moved Lamp
// shade back.", "Cloud spaces: deleted Archive", "Cloud spaces: undone:
// Restored Archive.", "Cloud spaces: made
// Terrace private", "Cloud spaces: made project Shed in My public
// projects", "Cloud spaces: opened Terrace", "Cloud spaces: failed:
// <class>", "Cloud spaces: not sent (MitCad Cloud is off)".

#include <functional>

#include <QHash>
#include <QJsonObject>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include "SpaceData.hpp"

namespace mitcad {

class CloudSpaces : public QObject {
  Q_OBJECT

public:
  using Answer = std::function<void(const QJsonObject& answer)>;
  // A change's end: its failure in words ("" done), and whether it was a
  // name already in the target (asked again in place).
  using Done = std::function<void(const QString& error, bool nameTaken)>;

  struct Host {
    // MitCad Cloud is on (CloudConsent, as the window follows it).
    std::function<bool()> enabled;
    // Signed in with an account (not the app's own identity, not none).
    std::function<bool()> account;
    // The service's address.
    std::function<QString()> service;
    // A core command on a thread of its own; `done` on the UI thread.
    std::function<void(const QJsonObject& command, Answer done)> run;
    // The working copy's folder of a project of a space (cloudWorkingCopyFolder).
    std::function<QString(const QString& space, const QString& project, const QString& id)> folder;
    // Opens the working copy at `root` as the window's project.
    std::function<void(const QString& root)> openWorkingCopy;
  };

  explicit CloudSpaces(Host host, QObject* parent = nullptr);

  // On with an account: the cloud groups can be shown.
  bool available() const;
  // The spaces and each group's top level fetched again (each show of the
  // Start page, and after Undo); nothing while not available.
  void load();
  // Off or signed out: nothing kept.
  void reset();
  bool loaded() const { return m_loaded; }
  bool loading() const { return m_loading; }
  // Why the last load failed, in words ("" it did not).
  const QString& loadError() const { return m_loadError; }
  const QString& plan() const { return m_plan; }
  bool pro() const { return spaces::proPlan(m_plan); }
  const QVector<spaces::Space>& spaceList() const { return m_spaces; }
  // The groups: Projects, then the cloud groups once loaded.
  QVector<spaces::Group> groups() const;

  // A space root's or folder's contents, fetched yet.
  bool filled(const QString& parentId) const { return m_filled.contains(parentId); }
  bool filling(const QString& parentId) const { return m_filling.contains(parentId); }
  // Its folders and projects that `group` shows, folders first, by name.
  QVector<spaces::Item> children(const QString& parentId, const spaces::Group& group) const;
  // How many of them (-1 not fetched yet).
  int count(const QString& parentId, const spaces::Group& group) const;
  const spaces::Item* item(const QString& id) const;
  const QHash<QString, spaces::Item>& items() const { return m_items; }
  // A folder's name, or the group's title for a space root (personal: My
  // public projects).
  QString placeName(const QString& id) const;
  // The space a folder or root is in ("" not known).
  const spaces::Space* spaceOf(const QString& id) const;
  // "My public projects › Workshop › Roof trusses".
  QString pathText(const QString& id) const;
  // A folder's contents fetched, once (its first opening).
  void fill(const QString& folderId);
  // The folders and projects fetched whose name holds `text`.
  QVector<spaces::Item> search(const QString& text) const { return spaces::searchItems(m_items, text); }

  // The changes. Each logs and updates what was fetched from its answer.
  void rename(const QString& id, const QString& name, Done done);
  void move(const QStringList& ids, const QString& toId, Done done);
  void newFolder(const QString& parentId, const QString& name,
                 std::function<void(const QString& error, bool nameTaken, const QString& id)> done);
  void remove(const QString& id, Done done);
  void setPrivate(const QString& id, bool makePrivate, const QString& licence, Done done);
  // The last move, rename or delete, undone (once).
  bool canUndo() const { return m_canUndo; }
  void undo(Done done);
  // A new project in a space root or folder, opened as the window's
  // project once made.
  void createProject(const QString& parentId, const QString& name, const QString& licence, bool makePrivate,
                     Done done, const QStringList& tags = {});
  // Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, the Start
  // page's add card): a new project in a space root or folder whose only
  // design is a copy of the saved design file `design`, with its tags; the
  // design and its project stay as they are and no working copy is opened
  // over it. `done` gets the new project (the service's answer's
  // "project", empty on a failure) and a failure of its tags in words
  // ("" kept or none), once the tags were set. Logs "Cloud spaces:
  // published a copy of Bench.mitcad as Bench in My public projects".
  using Published = std::function<void(const QString& error, bool nameTaken, const QJsonObject& project,
                                       const QString& tagsError)>;
  void publishDesign(const QString& parentId, const QString& name, const QString& licence, bool makePrivate,
                     const QString& design, const QStringList& tags, Published done,
                     const QJsonObject& instructions = QJsonObject());
  // A project's or a design's tags, the whole list replaced
  // (mitcad-cloud#52, #55); `name` names a design, which is not listed.
  void setTags(const QString& id, const QStringList& tags, Done done, const QString& name = QString());
  // A project's description (mitcad-cloud#55, mitcad#2387); empty clears it.
  void setDescription(const QString& id, const QString& description, Done done);
  // The tags in use that start with `typed`, the most used first.
  void suggestTags(const QString& typed, std::function<void(const QStringList& tags)> done);
  // Publish… of a project (mitcad#2363): `fields` the publication's title,
  // description, tags, category and licence; `images` the pictures
  // uploaded with it (paths on this computer); `viewer` the designs' .glb
  // files, joined by the core into the publication's one 3D view
  // (mitcad#2387). `publication` is the service's answer, empty on a
  // failure (`error` in words).
  void publish(const QString& projectId, const QJsonObject& fields, const QStringList& images,
               const QStringList& viewer,
               std::function<void(const QString& error, const QJsonObject& publication)> done);
  // A project's public page: its publications, newest first ({} when it
  // cannot be read).
  void projectPublic(const QString& projectId, std::function<void(const QJsonObject& project)> done);
  // A cloud project opened (its working copy made or brought up to date).
  void open(const QString& id, Done done);
  // Download a Copy…: the project's files as a plain local folder.
  void downloadCopy(const QString& id, const QString& dir, std::function<void(const QString& error, const QString& root)> done);
  // Move Project to MitCad Cloud… of the local project at `source`
  // (mitcad#2467, the Start page's add card in its move form, mitcad#2486):
  // as one project (`parts` empty), or a project per part in a new folder
  // named `name`, each with `tags`. Nothing is opened here: `done` gets the
  // projects made, the one project's create_project answer (its "root" the
  // working copy to open; without one for a split or a failure, then only
  // the designs whose saved versions wait or stay out, mitcad#6491,
  // MoveProject.hpp) and a failure of the tags in words ("" kept or none),
  // once the tags were set. Logs
  // "Cloud spaces: moved the local project Lamp to MitCad Cloud", "Cloud
  // spaces: moved the part legs", "Cloud spaces: moved 3 parts to Lamp".
  using Moved = std::function<void(const QString& error, bool nameTaken, int made, const QJsonObject& answer,
                                   const QString& tagsError)>;
  void moveLocal(const QString& source, const QString& name, const QString& parentId, const QString& licence,
                 bool allHistory, const QVector<spaces::Part>& parts, const QStringList& tags, Moved done);

signals:
  // What was fetched changed (loaded, filled, a change made).
  void changed();
  // A notice for the right column's top: the change in words, whether it
  // has Undo, whether it is a failure.
  void notice(const QString& text, bool undo, bool error);

private:
  // Runs a command while available; else answers "not sent" at once.
  void send(const QJsonObject& command, Answer done);
  QString service() const;
  // The children of `parentId` read from an answer, replacing what was
  // fetched of it.
  void store(const QString& parentId, const QVector<spaces::Item>& items);
  void forget(const QString& id);
  // The space's name for its working copies' folders.
  QString workingSpace(const QString& id) const;
  // The organization's name for a refusal's words ("" a personal space).
  QString whereOf(const QString& id) const;
  void runUndo(const QVector<QJsonObject>& commands, int at, Done done);
  void movePart(const QString& source, const QString& folderId, const QString& licence, bool allHistory,
                const QVector<spaces::Part>& parts, int at, const QStringList& madeIds, const QStringList& tags,
                const QJsonObject& versions, Moved done);
  // `tags` set on each of `ids` from `at` on; the first failure in words
  // ("" none) told at the end.
  void tagEach(const QStringList& ids, const QStringList& tags, int at, const QString& failure,
               std::function<void(const QString& failure)> done);

  Host m_host;
  quint64 m_generation = 0; // answers of an earlier load are dropped
  bool m_loaded = false;
  bool m_loading = false;
  QString m_loadError;
  QString m_plan;
  QVector<spaces::Space> m_spaces;
  QHash<QString, spaces::Item> m_items;
  QSet<QString> m_filled;
  QSet<QString> m_filling;
  spaces::Change m_last;
  bool m_canUndo = false;
};

} // namespace mitcad
