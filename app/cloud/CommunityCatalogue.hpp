// SPDX-License-Identifier: MIT
#pragma once

// The Community catalogue as Insert from Library reads it (mitcad#6700):
// the service answers at most 48 components at a time, and this says which
// page is to be asked for next, keeps what came, each component once, and
// counts what each group of the tree still has to come. The browser sends
// the questions (LibraryBrowser::askCommunity) and lists the components.
//
// One search at a time: its text and, in a language of the user's own, the
// English searches it stands for (mitcad#7930), each a question of its own, as
// the service wants every word of one; a component that several of them find
// is there once. For it the group shown is read first, then the
// whole catalogue, so that every group of the tree has its components
// whichever is open. Another search, group or check box drops the page on
// its way; a reading left unfinished, or whose page failed, goes on from
// that page at the next question. Qt Core only, read by the unit test
// cloud_library_data.

#include <optional>

#include <QHash>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "../library/PartGroups.hpp"
#include "../library/PartRegions.hpp"
#include "CloudLibraryData.hpp"

namespace mitcad::cloudlibrary {

// A curated group's path ("Fasteners/Screws") as a group of the part grid.
PartGroupPath groupPathOf(const QString& path);

// The groups the curators moved (mitcad#6930): the key (groupKey) of each
// path a group of `tree` had before, with its key now. A path that another
// group of the tree has now is that group's.
QHash<QString, QString> movedGroups(const QList<Group>& tree);
// The path of the group of the key `key` as `tree` writes it; "" when the
// tree lacks it (the catalogue takes a group's earlier path too).
QString pathOfKey(const QList<Group>& tree, const QString& key);
// Whether `path` (names in any case) leads to a group of `tree`: a group has
// it now or had it before the curators moved it (mitcad#6934). A library's
// next version with any other path proposes a new group.
bool isCommunityPlace(const QString& path, const QList<Group>& tree);

// MitCad's Pro and Enterprise libraries in Insert from Library's list
// (mitcad#6093, mitcad#7159): MitCad Cloud's switch and the check box.
struct SubscriberLibraries {
  bool shown = false;    // MitCad Cloud lets MitCad show them: there is a check box
  bool selected = false; // the check box
  // Whether the catalogue's are listed.
  bool fromCatalogue() const { return shown && selected; }
  // Whether a component of a library on this computer is listed, by the
  // access level of the version its tile inserts (accessToInsert). While
  // MitCad Cloud does not show them, one is listed as any other library's:
  // without the check box there would be no way to it.
  bool listsInstalled(const QString& access) const;
};
// The access level of the version that the tile of a component on this
// computer inserts: `kept`, the level of the version on this computer, or
// that of `toGet` (versionToGet) in library_info's `versions` when the
// Version field chooses that newer one.
QString accessToInsert(const QString& kept, const QList<LibraryVersion>& versions, const QString& toGet);

class CommunityCatalogue {
public:
  // One page to ask for.
  struct Question {
    QString text;  // the search
    QString asked; // what the service is asked for: the text or an English one
    QString group; // its key (groupKey), "" the whole catalogue
    bool subscriber = false;
    QString cursor; // "" the first page
    int number = 0; // tells an answer whose question it is
  };
  enum class Taken {
    Dropped, // of a question that is no longer the one asked
    Failed,  // what came before stays; the next question asks again
    Read,
  };

  // The page to ask for now, for this search with `group` shown; nothing
  // while that page is on its way already or when all is read. `english`: the
  // searches that are asked for beside the text.
  std::optional<Question> next(const QString& text, const QString& group, bool subscriber,
                               const QStringList& english = {});
  // A card names its component's home alone: one that comes for a group its
  // home is not in is in that group too (otherGroupPaths, mitcad#6930).
  Taken take(const Question& question, const QJsonObject& answer);
  // A page is on its way.
  bool reading() const { return m_asked.has_value(); }
  // The page on its way is dropped.
  void stop() { m_asked.reset(); }
  // Everything forgotten (Update).
  void clear();

  // The search answered last, whose components these are.
  const QString& text() const { return m_text; }
  // What came for the last search answered: also the components for
  // subscribers read while the check box was on.
  const QList<Component>& components() const { return m_components; }
  // Those of them listed with the check box on or off.
  QList<Component> listed(bool subscriber) const;
  // The components each group of `tree` (the service's counts, readGroups)
  // has beyond those read, for the search `text`: none for a group that is
  // read to its end, and none while a search is on, which the counts do not
  // follow. The service counts a component in the groups of all its
  // categories. `installed`: the components of Community libraries on this
  // computer, which have tiles of their own (library, key, groupPath,
  // otherGroupPaths) in all of them. A tree counted under `units` and
  // `standards` too (Group::shown) says of those to come how many the two
  // show (PartGroupMore::shown, mitcad#7833).
  QList<PartGroupMore> toCome(const QList<Group>& tree, const QString& text, bool subscriber,
                              const QList<Component>& installed, UnitsShown units = UnitsShown::Both,
                              StandardsShown standards = StandardsShown::All) const;

private:
  struct Reading {
    QString cursor;     // the page to go on from
    bool ended = false; // no more pages
    bool whole = false; // and the service had no more, by its last page
  };
  static QString keyOf(const QString& asked, const QString& group, bool subscriber);
  bool ended(const QString& asked, const QString& group, bool subscriber) const;
  // The group, a group above it or the whole catalogue is read to its end.
  bool complete(const QString& asked, const QString& group, bool subscriber) const;

  QString m_text; // the search the components and the readings are of
  QList<Component> m_components;
  QHash<QString, Reading> m_readings;
  std::optional<Question> m_asked;
  int m_number = 0;
};

} // namespace mitcad::cloudlibrary
