// SPDX-License-Identifier: MIT
#pragma once

// The dialogs of component libraries (mitcad#64, mitcad#63):
// - LibrariesDialog: the sources (libraries, on or off, and Auto-update:
//   fetched in the background at start-up, mitcad#576), added by URL or
//   folder, fetched when asked.
// - LibraryBrowser: Insert from Library (mitcad#4070; Browse Components of
//   mitcad#1283 before, its tabs gone), one window of library components:
//   search with a licence filter and the Source filter (All sources,
//   Installed, My own, Community), the results as the part picker's grid
//   of previews (PartGrid, mitcad#418: groups, favourites, In this design),
//   details with the licence and the attribution, the version and the size
//   (with the Standard and Supplier filters, mitcad#949), the row's
//   designation and its suppliers' articles behind a button that opens
//   their table (mitcad#979, SupplierPartsDialog.hpp), linked or a copy.
//   While MitCad Cloud is on, the Community library's components join the
//   same tree of groups (mitcad#2776) with their pictures, versions and row
//   counts before their library is fetched (mitcad#4070); Insert on one
//   gets its library (a question naming its size, then the fetch), and the
//   component is then selected as an installed one to configure; a second
//   Insert places it. A Community library got once keeps offering MitCad
//   Cloud's newer approved versions in its Version row, marked not
//   downloaded, and Update asks MitCad Cloud for them (mitcad#4192).
//   Published designs of MitCad Cloud are Insert from Community's window
//   (cloud/CommunityInsertDialog.hpp).
// - LibraryPartsDialog: the design's library parts, each kept at the
//   version chosen for it: another version or size, what changes, the
//   update; and the parts list with the designations (a bill of
//   materials). Check for Newer Versions names a Community library's
//   newer approved version, got only when it is chosen (mitcad#4192).
// - PublishLibraryDialog: Publish to Library (mitcad#2907): the design added
//   to a library of one's own (made by MitCad under the Mitcad documents
//   folder, Libraries/<id>) and the library sent to the Community library
//   of MitCad Cloud for review; behind Git library (advanced), a library
//   folder chosen by hand, pushed to a git remote. Logs for the UI tests: "Publish to Library: library
//   <id> (new|own|account)", "Publish to Library: added <component> to
//   <id>", "Publish to Library: version <old> raised to <new>", "Publish to
//   Library: sent <id> <version>, <state>" or "Publish to Library: failed:
//   <words>", "Publish to Library: git section opened"; the git section's
//   lines "Publish: <what it says>". (Its entry for a community index went
//   with the index, mitcad#4070.)

#include <functional>
#include <optional>

#include <QDialog>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QMap>
#include <QSet>
#include <QString>
#include <QStringList>

#include "../cloud/CloudLibraryData.hpp"
#include "../library/ComponentForm.hpp"
#include "../library/OptionChooser.hpp"
#include "../library/SupplierPartsDialog.hpp"

class QCheckBox;
class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QRadioButton;
class QScrollArea;
class QToolButton;
class QTableWidget;

namespace mitcad {

class CloudCommunity;
class LibraryPreviews;
class ParameterForm;
class PartGrid;
struct PickerPart;
struct UsedPart;

// The size of a library part: a closed table's cascaded choices of its rows
// (Size, then Length), or an open table's chooser per option filtered by
// the rules (mitcad#810; app/library/OptionChooser.hpp).
using SizeChooser = OptionChooser;

class LibrariesDialog : public QDialog {
  Q_OBJECT

public:
  explicit LibrariesDialog(QWidget* parent = nullptr);

private:
  void reload();
  void addUrl(const QString& url);
  void fetch(bool all);
  void save();
  // The row's Auto-update greyed out while its source is off (mitcad#576).
  void greyAutoUpdate(int row);

  QTableWidget* m_table = nullptr;
};

// A library part chosen in the browser.
struct LibraryChoice {
  QString library;
  QString url;
  QString rev;
  QString version; // for people: "v1.0.0 (3f9a2c1)"
  QString component;
  QString name;
  QString config;
  // An open table's options as constants ({"Color": "'Black'", "Length":
  // "800 mm"}), insert_component's `parameters` (mitcad#810); empty for a
  // closed table. `config` is then the combination's row, if any. A
  // design with a form (mitcad#2691): the values tried on it.
  QJsonObject parameters;
  QString license;
  // The standard the part is named by (mitcad#949: the Standard filter's,
  // insert_component's `standard`); empty: its row's first.
  QString standard;
  bool link = true;
  // The manifest's mount frames of the part (mitcad#525): with any, Insert
  // from Library places it by one (Place Part). With `part`, only that
  // part's own frames.
  QJsonArray mounts;
  // What Place Component's card starts its options from (mitcad#2778): the
  // component's table as library_show gives it (with its `standards`), and
  // a design's form as the picker left it (the row chosen on it and the
  // values tried, componentform::LibraryEdit's).
  QJsonObject table;
  QString formConfig;
  QJsonObject formValues;
  // One part of a design of several parts (mitcad#2947): its id,
  // insert_component's `library.part`, and its name; both empty for every
  // part (or a design without parts).
  QString part;
  QString partName;
};

class LibraryBrowser : public QDialog {
  Q_OBJECT

public:
  // `cloud`: the window's community of MitCad Cloud, or null; while it is
  // on, the Community library's components are listed too and the Source
  // filter offers Community.
  // `formQuery`: as setFormQuery, given here so that the component the
  // browser selects as it opens shows its form at once.
  // `source`: the Source filter to open with ("all", "installed", "own",
  // "community"; Community Library's "community", mitcad#4070); one it
  // does not offer is All sources.
  explicit LibraryBrowser(QWidget* parent = nullptr, CloudCommunity* cloud = nullptr, JsonRunner formQuery = {},
                          const QString& source = QString());
  std::optional<LibraryChoice> choice() const { return m_choice; }
  // The design's model queries (mitcad#2691): a library design with a form
  // (its `form` with `library` and `values` has fields) shows the form panel
  // in place of the size and the options' choosers: its Row drop-down, its
  // sections and fields filtered by the rules, the notice of the
  // adjustments and the rules' warnings; Insert sends the values tried as
  // `parameters` and the row they match. Without it, the choosers as before.
  // Set later, the selected component is shown again with it.
  void setFormQuery(JsonRunner query);
  // The open design's library parts: the grid's In this design (mitcad#418).
  void setUsedParts(const QList<UsedPart>& used);
  // Closing keeps where the browser was left (the group shown and the
  // component selected; the keys libraryBrowser/view0/, the Installed
  // view's before mitcad#4070): the next one opens there.
  void done(int result) override;

private:
  // The group and the component the browser was left at last time, once,
  // on the first listing without a search; else the first tile. Logged
  // "Library browser opened where it was left: group <g>, component <k>".
  void restorePlace();
  QString m_restoreGroup;
  QString m_restoreKey;
  bool m_restorePending = false;
  // The item of m_items the grid's current tile is, or -1.
  int currentIndex() const;
  // library_search with the field's text and the filters, and the grid
  // from its answer. The grid's search field asks for it once the typing
  // pauses (PartGrid, TypingPause; mitcad#3997), not on every key.
  void search();
  // The grid's tiles from m_items, with the Community components' pictures
  // kept so far.
  QList<PickerPart> tileParts();
  // The last library_search's query and answer: the Community catalog's
  // answer shows its components with them (m_reuseSearch) rather than
  // running library_search again for the same query (mitcad#3997).
  QJsonObject m_searchQuery;
  QJsonObject m_searchAnswer;
  bool m_reuseSearch = false;
  void select();
  // The primary button, Insert; `enabled` whether it can now. Logs
  // "Library browser button: Insert", with " (off)" while disabled, when
  // that changes.
  void setPrimary(bool enabled);
  // The primary button pressed (or a tile activated).
  void primary();
  // After a Community library was fetched (mitcad#4070): that component of
  // the fetched library selected (by its key, its library's id, or its
  // library's address); false when it is not listed.
  bool selectFetched(const QJsonObject& wanted);
  void showVersion();
  // The chosen row's designation (following the Standard filter) under the
  // size (mitcad#949), and the button of its suppliers' articles
  // (mitcad#979).
  void showRowDetails();
  // The size's or the options' fields in the tab order after the version.
  void orderFields();
  // The Version drop-down where the details show it (mitcad#2691): with a
  // form, the form's first row (ParameterForm::addLeadingRow), in the
  // form's label column; else with the size's rows.
  void placeVersion();
  // The details column (one page that scrolls up and down, mitcad#2691) no
  // narrower than its page needs.
  void fitDetails();
  // The Part row of a design of several parts at the version shown
  // (mitcad#2947): All parts or one of them; hidden for a design without
  // parts, off for a copy (a copy takes the whole design).
  void showParts(const QJsonObject& component);
  void partsEnabled();
  // Update: fetches every enabled source, reports the failures in one
  // warning and refreshes the results (mitcad#317); with MitCad Cloud on,
  // checks the Community libraries got too (checkCommunityLibraries).
  void updateLibraries();
  // The search again, the selected item kept when it is still listed.
  void refresh();
  void insert();
  // The selected library design's form at the version shown (mitcad#2691),
  // in place of the size when it has fields; false otherwise.
  bool showForm(const QJsonObject& item, const QString& rev);
  // The form's edits, taken in order: the form asked again with the values
  // tried, a refusal said in words and the edit taken back.
  void takeFormEdits();
  // The row the size or the form's values are (the designation's).
  QString currentRow() const;
  // An item of the results the same after a new search.
  static QString itemKey(const QJsonObject& item);
  // Whether any enabled source has been fetched (the empty list's text).
  static bool anySourceFetched();

  QPushButton* m_sources = nullptr;
  QPushButton* m_update = nullptr;
  QLineEdit* m_search = nullptr;
  QComboBox* m_license = nullptr;
  QCheckBox* m_unlicensed = nullptr;
  // The results as the part picker's grid (mitcad#418), keyed by itemKey.
  PartGrid* m_grid = nullptr;
  QStringList m_keys;
  QLabel* m_details = nullptr;
  // The details column's page in a scroll area (mitcad#2691).
  QScrollArea* m_detailsArea = nullptr;
  // The Version drop-down's two places (placeVersion): the size's row
  // (m_versionRow, the drop-down in m_versionHome) and the form's leading
  // row (m_versionInForm).
  QWidget* m_versionRow = nullptr;
  QWidget* m_versionHome = nullptr;
  QWidget* m_versionInForm = nullptr;
  QComboBox* m_version = nullptr;
  // Version's form, with the Part row (mitcad#2947): All parts, or the
  // part's id as an item's data.
  QFormLayout* m_detailsForm = nullptr;
  QComboBox* m_part = nullptr;
  SizeChooser* m_size = nullptr;
  QLabel* m_rowDetails = nullptr;
  // Supplier Articles (n)… and what its table shows (mitcad#979).
  QPushButton* m_supplierButton = nullptr;
  SupplierPartsRequest m_supplierRequest;
  QRadioButton* m_link = nullptr;
  QRadioButton* m_copy = nullptr;
  // Insert (setPrimary), the dialog's default button.
  QPushButton* m_primary = nullptr;
  QString m_primaryLogged;
  QJsonArray m_items;
  QJsonObject m_shown; // library_show of the selected item's version
  std::optional<LibraryChoice> m_choice;
  // A library design's form (mitcad#2691), shown in place of m_size.
  JsonRunner m_formQuery;
  ParameterForm* m_form = nullptr;
  bool m_withForm = false;
  componentform::LibraryEdit m_formEdit;
  QJsonObject m_formAnswer;
  QList<QJsonObject> m_formPending;

  // Community components in the one tree (mitcad#2776): opening a group or
  // searching asks MitCad Cloud's catalogue (askCommunity, once per search
  // text and group); its components are listed beside the installed ones
  // with their library's name and the Community and Verified badges. The
  // Source filter: All sources, Installed, My own, Community.
  void askCommunity();
  bool communityOn() const;
  CloudCommunity* m_cloud = nullptr;
  QComboBox* m_source = nullptr;
  QList<cloudlibrary::Component> m_community;
  QString m_communityAsked;
  QString m_communityText; // the search the listed Community components answer
  QString m_groupSeen;

  // A Community component before its library is fetched (mitcad#4070):
  // its picture (asked of LibraryPreviews as its tile is listed, the tiles
  // made again once some came), its details with the catalogue's version
  // and rows, and the Version row once library_info lists the library's
  // versions (hidden until then, never an empty drop-down). Update asks
  // every listed one's picture `again` (mitcad#4684): a changed one
  // replaces the kept file, and its tile and the details show it at once
  // (m_previewGenerations; the details' document made anew).
  void askPreviews(bool again = false);
  void showPreviews();
  QString cloudDetails(const QJsonObject& item) const;
  void askVersions(const QJsonObject& item);
  void showCloudVersions(const QJsonObject& item);
  // Insert on one: the question with the version's size, the fetch from
  // MitCad Cloud (said in the details while it runs), the search again and
  // the fetched component selected as an installed one to configure.
  void getCommunityLibrary(const QJsonObject& item);
  LibraryPreviews* m_previews = nullptr;
  QHash<QString, QString> m_previewFiles; // item key -> picture file
  bool m_previewsPending = false;
  QHash<QString, int> m_previewGenerations; // picture file -> times written while open
  bool m_previewsWritten = false;           // a picture written since showPreviews
  QHash<QString, QList<cloudlibrary::LibraryVersion>> m_cloudVersions; // by library
  QSet<QString> m_versionsAsked;
  bool m_fetching = false;

  // A Community library got once (mitcad#4192): an installed library whose
  // address is in MitCad Cloud (its item's `cloud_library`). Its Version
  // row lists the kept versions with library_info's (fillVersions:
  // "0.2.0 (not downloaded)", newest first, the newest preselected once
  // they are read); one not downloaded shows the catalogue's details and
  // picture (showNotDownloaded), and Insert gets it as a Community
  // component's Insert does, then selects it as installed. A kept version
  // is never downloaded again.
  void fillVersions(const QJsonObject& item, bool newest);
  void showNotDownloaded(const QJsonObject& item);
  // The Community component of an installed one at `version`: the
  // catalogue's (asked per library once, askCatalogueOf), else made from
  // the installed item.
  QJsonObject cloudItemOf(const QJsonObject& item, const QString& version) const;
  void askCatalogueOf(const QString& library);
  void askPreview(const QJsonObject& cloudItem, bool again = false);
  // The Community library's id of an item: a catalogue component's
  // library, an installed one's `cloud_library`; "" none.
  static QString cloudLibraryOf(const QJsonObject& item);
  // The version the Version row has chosen of a Community library (one
  // not downloaded too), else the item's.
  QString chosenCloudVersion(const QJsonObject& item) const;
  // Update's part for the Community libraries got (mitcad#4192): the
  // catalogue and each one's library_info read again, nothing downloaded;
  // a report names those with a newer version.
  void checkCommunityLibraries();
  QJsonArray m_kept; // library_show's versions of the selected installed item
  QList<cloudlibrary::Component> m_catalogued; // askCatalogueOf's answers
  QSet<QString> m_catalogueAsked;
};

// A change of a part the dialog asks for.
struct LibraryPartChange {
  QString component; // uid
  QString rev;       // empty: unchanged
  QString config;    // empty: unchanged
};

class LibraryPartsDialog : public QDialog {
  Q_OBJECT

public:
  // `parts`: the library_parts query's "parts"; `list`: the parts_list
  // query's "rows".
  LibraryPartsDialog(const QJsonArray& parts, const QJsonArray& list, QWidget* parent = nullptr);
  // The changes when accepted with Update.
  QList<LibraryPartChange> changes() const;
  // The window's community of MitCad Cloud while it is on, else null
  // (mitcad#4192): Check for Newer Versions asks it for the versions of
  // the parts' Community libraries (nothing downloaded); a newer one is
  // named in Status and listed in Version as not downloaded, and choosing
  // it asks, then gets it (as Insert from Library's Get Library does).
  void setCommunity(CloudCommunity* cloud) { m_cloud = cloud; }

private:
  struct Part {
    QJsonObject part;   // from the query
    QJsonObject shown;  // library_show of the library (versions)
    QString rev;        // the chosen version (full id)
    QString config;     // the chosen row
  };
  void load(int index);
  void selectPart();
  void versionChosen();
  void showChanges();
  void checkNewer();
  void getMissing();

  QList<Part> m_parts;
  QTableWidget* m_table = nullptr;
  QComboBox* m_version = nullptr;
  SizeChooser* m_size = nullptr;
  // The chosen part's suppliers' articles behind a button (mitcad#949,
  // mitcad#979) and what its table shows.
  QPushButton* m_supplierButton = nullptr;
  SupplierPartsRequest m_supplierRequest;
  QPlainTextEdit* m_changes = nullptr;
  QPushButton* m_update = nullptr;
  QPushButton* m_get = nullptr;
  bool m_loading = false;

  // A part of a Community library (mitcad#4192): its library's id in MitCad
  // Cloud ("" for another library, or while MitCad Cloud is off), and a
  // version of it got when it is chosen.
  QString cloudLibraryOf(const Part& part) const;
  void getVersion(int index, const QString& version);
  CloudCommunity* m_cloud = nullptr;
  QHash<QString, QList<cloudlibrary::LibraryVersion>> m_cloudVersions; // by library
  bool m_fetching = false;
};

class PublishLibraryDialog : public QDialog {
  Q_OBJECT

public:
  // `design`: the open design as a single-file design; `preview`: an
  // image of the view; `author`: "Name <email>" for the version, or "".
  PublishLibraryDialog(std::function<QString()> design, std::function<QImage()> preview, QString author,
                       QWidget* parent = nullptr);
  // The window's MitCad Cloud (mitcad#2907): Publish sends the library to
  // its Community library (turning it on and signing in first), the
  // account's libraries join the list, the group picker shows the
  // Community tree (mitcad#2776). Null: no MitCad Cloud in this window.
  void setCommunity(CloudCommunity* cloud);
  // The open design's file: remembered as published to the library (the
  // Library Manager opens on its libraries); the dialog opens on the
  // library it was published to last.
  void setDesignPath(const QString& path);
  // The design's name: the component's name until one is typed.
  void setDesignName(const QString& name);
  // The author of a new library: the account's name while signed in, else
  // the version settings' name ("" none).
  void setAuthorName(std::function<QString()> name) { m_authorName = std::move(name); }
  // The Library Manager button: opens the manager on the library's folder.
  void setOpenManager(std::function<void(const QString& dir)> open) { m_openManager = std::move(open); }
  // MitCad Cloud not available (mitcad#2988, cloudAvailable()): no Publish
  // and no Library Manager button; Save to Library Only adds the design to
  // the library on this computer, and the Git library section stays.
  void hideCloud();

private:
  // The Library list: the user's own libraries (this computer's, those the
  // account has in MitCad Cloud named as such) and New library…; `select`
  // a folder to choose, "" the design's last one, else the first.
  void fillLibraries(const QString& select = QString());
  void listAccountLibraries();
  void libraryChanged();
  // The read-only ids under the names.
  void updateIds();
  QString newLibraryId() const;
  QString componentId(const QString& dir) const;
  // Publish: library_add into the library's folder (made first for a new
  // library), then library_submit to MitCad Cloud.
  void publish();
  // Save to Library only: library_add alone, nothing sent.
  void saveOnly();
  // MitCad Cloud on and signed in with an account, asking to sign in
  // first; false (and said) when that did not finish.
  bool readyForCloud();
  // The chosen library's folder with the design added, "" when it failed
  // (said in the dialog).
  QString addToChosenLibrary();
  // Sends `dir` to MitCad Cloud: its version raised first when that
  // version was sent before.
  void send(const QString& dir);
  void submit(const QString& dir, const QString& id, const QString& name);
  void showResult(const QString& text, bool failed = false);
  void setBusy(bool busy);
  // The component's fields as library_add takes them.
  QJsonObject componentFields(const QString& dir, const QString& id) const;
  // library_add into `dir`, recorded as a version of its project when it
  // is one; the answer ("" error none) and the files written.
  QJsonObject addComponent(const QString& dir, const QString& id, QStringList& paths);
  void recordVersion(const QString& dir, const QStringList& paths, const QString& id, bool sayIt);
  // The group picker (mitcad#2776) for the component's place.
  void choosePlace();
  // Git library (advanced): a library folder chosen by hand, pushed to a
  // git remote.
  void setGitOpen(bool open);
  void folderChanged();
  void add();
  void push();
  void say(const QString& text);

  std::function<QString()> m_design;
  std::function<QImage()> m_preview;
  QString m_author;
  std::function<QString()> m_authorName;
  std::function<void(const QString&)> m_openManager;
  QComboBox* m_library = nullptr;
  QWidget* m_newLibrary = nullptr;
  QLineEdit* m_libraryName = nullptr;
  QLabel* m_libraryId = nullptr;
  QComboBox* m_libraryLicense = nullptr;
  QLabel* m_libraryStatus = nullptr;
  QLineEdit* m_name = nullptr;
  QLabel* m_id = nullptr;
  QLineEdit* m_category = nullptr;
  QLineEdit* m_standard = nullptr;
  QLineEdit* m_keywords = nullptr;
  QCheckBox* m_withPreview = nullptr;
  QPlainTextEdit* m_notes = nullptr;
  QLabel* m_result = nullptr;
  QPushButton* m_publish = nullptr;
  QPushButton* m_saveOnly = nullptr;
  QPushButton* m_manager = nullptr;
  // Git library (advanced).
  QToolButton* m_gitToggle = nullptr;
  QWidget* m_git = nullptr;
  QLineEdit* m_folder = nullptr;
  QLabel* m_status = nullptr;
  QLineEdit* m_remote = nullptr;
  QPlainTextEdit* m_log = nullptr;
  CloudCommunity* m_cloudCommunity = nullptr;
  QString m_designPath;
  QString m_designName;
  // The account's libraries in MitCad Cloud (my_libraries), once read.
  QList<cloudlibrary::AccountLibrary> m_accountLibraries;
  // The library sent to or added to last: chosen again when the list fills.
  QString m_lastDir;
  bool m_busy = false;
};

} // namespace mitcad
