// SPDX-License-Identifier: MIT
#pragma once

// The pages of Preferences and where each setting is shown (mitcad#5812,
// docs/ui-conventions.md "Where a new preference goes"): the pages under
// their groups (Look, Work, Files, Input, Connect), each with its icon and
// a line saying what it holds, the sections of a page, and the placement
// table that puts every row of the settings' forms on its page and in its
// section by the row's control's object name.
//
// ViewController::showPreferences builds the settings' rows in forms by
// subject of origin ("general", "display", "sketch", "assembly");
// composePreferencePages then moves each row, or each setting of a row that
// holds several side by side, to the section of its page here. A row the
// table does not name is logged ("Preferences row not placed: ...") and
// shown at the end of its form's fallback page, so that a setting added
// without a place is still reachable and a UI test names it. The same table
// decides which settings Restore Defaults puts back on a page
// (preferencePageOfRow), and where an old page id (`display`, the pages
// before mitcad#5812) opens: on the page that now holds the setting asked
// for, else on the first page that holds its settings.

#include <vector>

#include <QHash>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// A group of pages: a heading in the page list.
struct PreferenceGroup {
  const char* id;
  const char* name; // translated in the context View
};

struct PreferencePage {
  const char* id;    // stable: the command tools.preferences.<id>, links, Restore Defaults
  const char* name;  // translated in the context View
  const char* group; // PreferenceGroup::id
  const char* icon;  // an icon of app/icons for the page list
  // The Settings window's row of icons (MITCAD_MAC_UI): a system symbol,
  // and an older system's if the first is newer.
  const char* symbol;
  const char* otherSymbol;
  // What the page holds, one line under its name (translated in View).
  const char* description;
  // Separated by spaces; an underscore is a space within a keyword
  // (mitcad#1189). Also the names of the pages before mitcad#5812 whose
  // settings the page holds ("display"), so that the command search finds
  // the pages that hold them.
  const char* keywords;
};

// A section of a page: a titled group of rows. A standalone section is a
// row that is a titled group itself (Light sources), shown in its place.
struct PreferenceSection {
  const char* page;
  const char* title; // translated in the context View
  bool standalone = false;
};

// Where a row is shown: `key` is the object name of a control in the row
// (any control of the setting: a row with several settings side by side is
// split at the gaps between them, each part placed by its own controls), or
// "text:" and the label's source text in the context
// mitcad::ViewController for a row whose controls have no object name.
struct PreferenceRowPlace {
  const char* key;
  const char* page;
  const char* section; // PreferenceSection::title of the page
};

// An old page id (before mitcad#5812) and the pages that hold its settings
// now, the first opened when no setting is named.
struct PreferencePageAlias {
  const char* id;
  std::vector<const char*> pages;
};

const std::vector<PreferenceGroup>& preferenceGroups();
// Every page in its order, MitCad Cloud's and the links' included.
const std::vector<PreferencePage>& allPreferencePages();
// The pages shown: every page, MitCad Cloud's and the MitCad links' only
// with `cloud` (mitcad#2988, cloudAvailable()).
std::vector<PreferencePage> preferencePagesShown(bool cloud);
const std::vector<PreferenceSection>& preferenceSections();
const std::vector<PreferenceRowPlace>& preferenceRowPlaces();
const std::vector<PreferencePageAlias>& preferencePageAliases();

// The page of `id` among all pages, nullptr for none.
const PreferencePage* findPreferencePage(const QString& id);
// The page a row's key (PreferenceRowPlace::key) is on; empty for a key the
// table does not have.
QString preferencePageOfRow(const QString& key);
// The page an id opens: a page's own id as it is; an old page id
// (`display`) the page that holds `setting` (a control's object name) when
// it is one of the alias's pages, else the alias's first page; an unknown
// id empty.
QString resolvePreferencePage(const QString& id, const QString& setting = QString());
// The keywords of a page as the command search and Preferences' search take
// them (an underscore is a space within a keyword).
QStringList preferencePageKeywords(const PreferencePage& page);
// A page's one line, in the interface's language.
QString preferencePageDescription(const PreferencePage& page);

// The note a command card's page shows about a shared setting it reads
// that is on another page (Default distance on Design), empty for none.
QString preferencePageNote(const QString& page);

// Builds the pages' bodies from `forms`, the widgets of the forms by their
// origin ("general", "display", "sketch", "assembly": a QFormLayout each)
// and of the pages made whole ("navigation", "cache", ...): each page's
// header (its name and line) and its sections with the rows the table puts
// there, or the whole page's widget. `pane`: the Settings window's panes
// (a row of only a control stays in the field column, as the window's
// forms have it). Returns the body of each page by its id; the forms'
// emptied widgets go hidden into the first page that took a row of theirs.
QHash<QString, QWidget*> composePreferencePages(const QHash<QString, QWidget*>& forms, bool pane);

// The object names of a widget and its children, in their order (the keys
// of a row, for the placement and for tests).
QStringList preferenceRowKeys(const QWidget* widget);

} // namespace mitcad
