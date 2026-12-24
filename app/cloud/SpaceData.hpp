// SPDX-License-Identifier: MIT
#pragma once

// The Start page's projects grouped by where they live (mitcad#2336,
// app/COMMANDS.md "The Start tab"): the groups and what each shows, the
// core's commands of MitCad Cloud's spaces and their answers read, the
// failures and notices in words, the undo of the last move, rename or
// delete (a delete goes to the service's trash, mitcad#2386), the
// usage on a group's header, the icon of a project row, and the parts of
// Move to MitCad Cloud as a project per folder. Plain Qt Core, for
// app.unit; the calls themselves are CloudSpaces', the rows StartGroups'.
//
// The groups, in this order:
//
//   Projects             the project folders on this computer, local or
//                        with a git remote (always)
//   My public projects   the personal space's public projects, while
//                        MitCad Cloud is on with an account
//   My private projects  the personal space's private projects, only with
//                        Pro (a paid plan)
//   <organization>       each organization space the account belongs to
//                        (private to it)
//
// A folder of the personal space is shown in both of its groups (with Pro),
// each with the projects of its kind: a folder may hold public and private
// projects, and is the workspace, not what is shared.

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

struct ProjectRow;
struct RowMarks;

namespace spaces {

// A space's storage (bytes; -1 not known, a limit of -1 none).
struct Usage {
  qint64 used = -1;
  qint64 limit = -1;
  bool known() const { return used >= 0; }
};

// A space of the account (`spaces`).
struct Space {
  QString id;
  QString kind; // "personal" or "organisation"
  QString name;
  QString rootId;
  QString role; // the account's role in it ("" none)
  Usage usage;
  bool personal() const { return kind == QLatin1String("personal"); }
};

// A folder or project of a space (`children`).
struct Item {
  enum class Kind { Folder, Project };
  Kind kind = Kind::Project;
  QString id;
  QString name;
  QString parentId;
  QString spaceId;
  QString access;  // the account's role on it ("" no access)
  QString licence; // a project's SPDX id ("" none)
  bool isPrivate = false;
  QStringList tags; // a project's tags (mitcad-cloud#52)
  QString description; // a project's description, Markdown as written (mitcad-cloud#55)

  bool folder() const { return kind == Kind::Folder; }
  bool readable() const { return !access.isEmpty() && access != QLatin1String("viewer"); }
  // Rename, move, delete, make private or public: the Manager role.
  bool manageable() const { return access == QLatin1String("manager"); }
  // New Folder, a new project or a move into it: Editor or more.
  bool editable() const { return access == QLatin1String("editor") || access == QLatin1String("manager"); }
};

enum class GroupKind { Projects, Public, Private, Organisation };

// A group of the Start page's left column.
struct Group {
  GroupKind kind = GroupKind::Projects;
  QString key;     // "projects", "public", "private", "org:<space id>": the remembered state's key
  QString title;   // the header: "Projects", "My public projects", the organization's name
  QString addText; // the add row: "Add Project…", "New Public Project…"
  QString spaceId;
  QString rootId;
  QString spaceName;
  QString role; // the account's role in the space
  Usage usage;  // shown on the header (the group that holds the quota)

  bool cloud() const { return kind != GroupKind::Projects; }
};

// Whether a plan is a paid one (Pro and up): not "", "community", "free".
bool proPlan(const QString& plan);

// The groups for the account: Projects, then, while `cloudShown` (MitCad
// Cloud on with an account), My public projects (the personal space), My
// private projects (with a paid plan) and each organization's space.
QVector<Group> groups(bool cloudShown, const QString& plan, const QVector<Space>& spaces);

// The groups a project can be moved or a design published into (the
// Start page's add card's Group, mitcad#2486, as New Project in MitCad
// Cloud's dialog lists them): My public projects and each organization's
// space where the account is an Editor or a Manager, in order.
QVector<Group> targetGroups(const QVector<Group>& groups);

// Whether a cloud group shows `item`: in a personal space's groups a
// project by its privacy and every folder; in an organization's all.
bool inGroup(const Item& item, const Group& group);

// The usage on a header: "1.2 of 5 GB" ("" not known); near the limit (90 %
// and more) in the warning color, with its tooltip in words.
QString usageText(const Usage& usage);
bool nearlyFull(const Usage& usage);
QString usageTip(const Usage& usage, const QString& where);

// The core's commands, for the service at `service`.
QJsonObject spacesCommand(const QString& service);
QJsonObject childrenCommand(const QString& service, const QString& id);
QJsonObject newFolderCommand(const QString& service, const QString& parentId, const QString& name);
QJsonObject renameCommand(const QString& service, const QString& id, const QString& name);
QJsonObject moveCommand(const QString& service, const QStringList& ids, const QString& parentId);
QJsonObject deleteCommand(const QString& service, const QString& id);
QJsonObject privateCommand(const QString& service, const QString& id, bool makePrivate, const QString& licence);
QJsonObject createCommand(const QString& service, const QString& parentId, const QString& name, const QString& dir,
                          const QString& licence, bool makePrivate);
QJsonObject openCommand(const QString& service, const QString& id, const QString& dir);
QJsonObject downloadCommand(const QString& service, const QString& id, const QString& dir);
// Move to MitCad Cloud of one part of a local project (`part` a top-level
// folder, "/" the files at its top; "" the whole project).
QJsonObject moveToCloudCommand(const QString& service, const QString& parentId, const QString& name,
                               const QString& dir, const QString& licence, const QString& source,
                               const QString& part, bool allHistory);
// Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480): a new project
// whose only design is a copy of the saved design file `design`; `client`
// the name the service shows with the upload's lock ("MitCad 0.70").
QJsonObject publishDesignCommand(const QString& service, const QString& parentId, const QString& name,
                                 const QString& dir, const QString& licence, bool makePrivate, const QString& design,
                                 const QString& client, const QJsonObject& instructions = QJsonObject());

// The answers read (an answer with an error reads as empty).
QVector<Space> readSpaces(const QJsonObject& answer, QString* plan);
Item readItem(const QJsonObject& resource);
QVector<Item> readItems(const QJsonObject& answer);

// Undo of Delete from MitCad Cloud…: back from the service's trash with
// what went with it (mitcad#2386).
QJsonObject restoreCommand(const QString& service, const QString& id);

// What failed, for its words.
enum class Action {
  Load,
  Open,
  Move,
  Rename,
  NewFolder,
  Delete,
  MakePrivate,
  MakePublic,
  Create,
  Download,
  Publish,
  Tag,      // a project's or a design's tags (mitcad#2387)
  Describe, // a project's description (mitcad#2387)
  Restore,
};

// An answer's failure in words ("" none): "Could not move Terrace: in
// Example Machines you may open projects but not move them. An admin of
// the organization can."; never an id, an address or the service's code.
// `name` what it was done to, `where` its space's name for people.
QString failureText(const QJsonObject& answer, Action action, const QString& name, const QString& where);
// The failure was a name already in the target (asked again in place).
bool nameTaken(const QJsonObject& answer);
// "Office desk is in Clients already: choose another name."
QString nameTakenText(const QString& name, const QString& where);
// A name typed for a folder or project, or why it cannot be one ("" fine).
QString nameProblem(const QString& name);

// Tags typed as one line ("garden, outdoor furniture"), as the service
// keeps them (mitcad-cloud#52): split at commas, lower case, spaces as
// hyphens, letters, digits and hyphens only, at most 32 characters each,
// no repeats, at most 12.
QStringList tagsFromText(const QString& text);
// A project's tags as one line to edit ("garden, lighting").
QString tagsText(const QStringList& tags);
QJsonObject tagsCommand(const QString& service, const QString& id, const QStringList& tags);
QJsonObject suggestTagsCommand(const QString& service, const QString& typed);

// The project card's details (mitcad#2387). A project's description
// (mitcad-cloud#55), trimmed; empty clears it.
QJsonObject descriptionCommand(const QString& service, const QString& id, const QString& description);
// A design of a cloud project as its public page (`project_public`) lists
// it: its file id, its path in the project and its tags (mitcad-cloud#55).
struct Design {
  QString fileId;
  QString path;
  QStringList tags;
};
// The designs (files whose path ends in .mitcad) of a public page's project.
QVector<Design> readDesigns(const QJsonObject& project);
// The design at `path` in the project ("parts/deck.mitcad"), else the one
// design of that file name; nullptr for none.
const Design* findDesign(const QVector<Design>& designs, const QString& path);
// Whether a public page's project is published: its `state`, else (a
// service before drafts) whether it has a publication. Projects are drafts
// from their first save; Publish makes them published.
bool publishedProject(const QJsonObject& project);

// The last move, rename or delete, for its notice and its Undo.
struct Change {
  enum class Kind { Move, Rename, Delete };
  struct Entry {
    QString id;
    QString name;    // its name before (a rename: the old one)
    QString from;    // the folder it was in (a move, a delete)
  };
  Kind kind = Kind::Move;
  QVector<Entry> entries;
  QString toId;    // a move's folder
  QString toName;  // its name for people
  QString newName; // a rename's new name
  bool projects = true; // every one moved is a project (the notice's word)
  // A delete: what was fetched of it and below it, and which of its
  // folders were filled, put back as they were by Undo.
  QVector<Item> removed;
  QStringList filled;
};

// "Moved Terrace to Garden.", "Moved 2 projects to Garden.", "Renamed
// Lamp shade to Lamp shades.", "Deleted Terrace from MitCad Cloud."
QString noticeText(const Change& change);
// "Moved Terrace back.", "Renamed Lamp shades back to Lamp shade.",
// "Restored Terrace."
QString undoneText(const Change& change);
// The commands that undo it: a rename back, a move back per folder it
// came from, or a delete's restore.
QVector<QJsonObject> undoCommands(const Change& change, const QString& service);
// The change a `resource_move` answer made (its `moved`).
Change movedChange(const QJsonObject& answer, const QString& toId, const QString& toName,
                   const QHash<QString, Item>& known);

// Move to MitCad Cloud as a project per folder (mitcad#2336): a part is a
// top-level folder of the local project, plus one for the designs at its
// top (named after the project).
struct Part {
  QString part;  // the folder's name, "/" the top's designs
  QString name;  // the new project's name
  int designs = 0;
};
// The parts of the project at `root` (its top-level folders that hold
// designs, by name, then its top's designs when there are any).
QVector<Part> splitParts(const QString& root, const QString& projectName);
// A project per folder is the default with more than a few folders.
bool splitByDefault(int topFolders);

// The search over what was fetched: the folders and projects whose name
// holds `text`, case ignored, by name. Nothing for spaces only.
QVector<Item> searchItems(const QHash<QString, Item>& items, const QString& text);

// One icon per project row (mitcad#2336): "folder" only on this computer,
// "git-remote" versions also in a git remote, the MitCad Cloud working
// copy's state ("cloud-synced", "cloud-offline"), "cloud-folder" a cloud
// folder, "cloud" a cloud project not on this computer; "warning" for a
// problem the marks name.
QString projectIcon(const ProjectRow& row, const RowMarks& marks);
// The row's kind in words for its tooltip: "Only on this computer",
// "Versions also on github.com", "MitCad Cloud".
QString kindText(const ProjectRow& row);
// A git remote's host ("github.com"; "" none).
QString remoteHost(const QString& url);

// The logs' lines: "Start page groups: Projects | My public projects
// (1.2 of 5 GB)", "Start page group public: Archive/ | Workshop/ (open) |
// Lamp shade | Terrace".
QString groupsLine(const QVector<Group>& groups);
QString groupLine(const Group& group, const QStringList& rows);

// The name the Start page gives a project on this computer (mitcad#5502):
// the display name set in Project Settings, else the project folder's name
// ("Icons"). Never the address or path of its git remote, which the
// Projects panel's default name is (defaultProjectName): that one is the
// row's tooltip (remoteText).
QString projectName(const ProjectRow& row);
// The rows with the Start page's names (projectName), in their order.
QVector<ProjectRow> withStartNames(QVector<ProjectRow> rows);
// A git project's remote for its tooltip (mitcad#5502): "Remote:
// github.com/acme/gripper", or a shared folder's path; "" for a project
// without a git remote.
QString remoteText(const ProjectRow& row);

} // namespace spaces
} // namespace mitcad
