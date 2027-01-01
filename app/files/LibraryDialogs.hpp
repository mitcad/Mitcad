// SPDX-License-Identifier: MIT
#pragma once

// The dialogs of component libraries (mitcad#64, mitcad#63):
// - LibrariesDialog: the sources (libraries, on or off, and Auto-update:
//   fetched in the background at start-up, mitcad#576), added by URL or
//   folder, fetched when asked.
// - LibraryBrowser: Insert from Library (mitcad#4070; Browse Components of
//   mitcad#1283 before, its tabs gone), one window of library components:
//   search with a licence filter and the Source filter (All,
//   Installed, My own, Community), the results as the part picker's grid
//   of previews (PartGrid, mitcad#418: groups, favourites, In this design),
//   details with the licence and the attribution, the version, linked or a
//   copy. The size and the options are chosen on Place Component's card,
//   which Insert opens for every component (mitcad#6923); where no card
//   follows (Replace Component, Mount Component's library part) the window
//   has them (LibrarySizes): the size with the Standard and Supplier
//   filters (mitcad#949), a design's form, the row's designation and its
//   suppliers' articles behind a button that opens their table (mitcad#979,
//   SupplierPartsDialog.hpp), and Modeled Threads.
//   While MitCad Cloud is on, the Community library's components join the
//   same tree of groups (mitcad#2776) with their pictures, versions and row
//   counts before their library is fetched (mitcad#4070); for one the main
//   button is Download (mitcad#6917), which gets its library, and the
//   component is then selected as an installed one and the button is
//   Insert, which opens its card. A Community library got once keeps
//   offering MitCad Cloud's newer approved versions in its Version row,
//   marked not downloaded (mitcad#4192), and Update downloads the newest one
//   of every Community library on this computer (mitcad#6917). Under
//   a Community component's details its votes and Report… (mitcad#1962,
//   cloud/ComponentVotes.hpp).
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
//   <words>", "Publish to Library: canceled", those of LibrarySending.hpp, "Publish to Library: git section opened"; the git section's
//   lines "Publish: <what it says>". (Its entry for a community index went
//   with the index, mitcad#4070.)

#include <functional>
#include <memory>
#include <optional>

#include <QDialog>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QMap>
#include <QPointer>
#include <QSet>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTimer>

#include "../cloud/CloudLibraryData.hpp"
#include "../cloud/CommunityCatalogue.hpp"
#include "../library/ComponentForm.hpp"
#include "../library/OptionChooser.hpp"
#include "../library/PartSearch.hpp"
#include "../library/SupplierPartsDialog.hpp"

class QCheckBox;
class QComboBox;
class QFormLayout;
class QKeyEvent;
class QLabel;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QRadioButton;
class QResizeEvent;
class QScrollArea;
class QShowEvent;
class QSplitter;
class QToolButton;
class QTableWidget;

namespace mitcad {

class CloudCommunity;
class ComponentVotes;
class KeptThreadsNote;
class LibraryPreviews;
class LibrarySending;
class ModeledThreadsPreview;
class ParameterForm;
class PartGrid;
class SelectedDetails;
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
  // Its threads modeled (mitcad#6716, insert_component's
  // `modeled_threads`), and whether its design has a cosmetic thread to
  // model: Place Component's card offers the choice then.
  bool modeledThreads = false;
  bool offersThreads = false;
  // The manifest's mount frames of the part (mitcad#525): with any, Place
  // Component places it by one. With `part`, only that part's own frames.
  QJsonArray mounts;
  // What Place Component's card makes its options from (mitcad#2778,
  // mitcad#6923): library_show's entry of the component, its library's
  // suppliers and the grid's supplier for the Supplier filter to start
  // with (empty when a size came with the choice). `config` is that size
  // then, empty for none.
  QJsonObject entry;
  QJsonArray suppliers;
  QString supplierFilter;
  // The card's options chosen already (mitcad#6920; kRowByName: a row by its
  // name): a size that came from a link, the search or a tile stays when a
  // hole is clicked.
  QStringList byHand;
  // One part of a design of several parts (mitcad#2947): its id,
  // insert_component's `library.part`, and its name; both empty for every
  // part (or a design without parts).
  QString part;
  QString partName;
};

// Where the size, the options and Modeled Threads of the component are
// chosen (mitcad#6923): on Place Component's card, which opens after the
// window, or in the window itself, where no card follows.
enum class LibrarySizes { OnCard, InWindow };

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
  // does not offer is All.
  // `linked`: a web page's link (mitcad#6182): opened on its component at
  // its version, with its row and Linked or Copy, instead of where the
  // browser was left. Nothing is fetched or inserted before the main button
  // (Download, then Insert).
  // `sizes`: with OnCard nothing of the component's design is read here (its
  // form, its options, its threads), only what the library's list says of it.
  // `piping`: Piping Component's window, with the filter "Only components
  // for pipes" (on at first, m_pipes) and a place of its own to be opened at.
  explicit LibraryBrowser(LibrarySizes sizes, QWidget* parent = nullptr, CloudCommunity* cloud = nullptr,
                          JsonRunner formQuery = {}, const QString& source = QString(),
                          const cloudlibrary::LinkedComponent* linked = nullptr, bool piping = false);
  std::optional<LibraryChoice> choice() const { return m_choice; }
  // The design's model queries (mitcad#2691): a library design with a form
  // (its `form` with `library` and `values` has fields) shows the form panel
  // in place of the size and the options' choosers: its Row drop-down, its
  // sections and fields filtered by the rules, the notice of the
  // adjustments and the rules' warnings; Insert sends the values tried as
  // `parameters` and the row they match. Without it, the choosers as before.
  // Set later, the selected component is shown again with it. InWindow only.
  void setFormQuery(JsonRunner query);
  // Under Modeled Threads, the threads of the size chosen that stay cosmetic
  // (mitcad#7715): read by `threads` in the background. InWindow only.
  void setThreadsPreview(std::shared_ptr<ModeledThreadsPreview> threads);
  // The open design's library parts: the grid's In this design (mitcad#418).
  void setUsedParts(const QList<UsedPart>& used);
  // Closing keeps where the browser was left (the group shown and the
  // component selected; the keys libraryBrowser/view0/, the Installed
  // view's before mitcad#4070): the next one opens there. The size, when the
  // user has changed it, too (libraryBrowser/size, mitcad#6923).
  void done(int result) override;

protected:
  // The details column's width at the dialog's (splitDetails).
  void resizeEvent(QResizeEvent* event) override;
  void showEvent(QShowEvent* event) override;
  // Enter while the selected component's details are read (insertSelected).
  void keyPressEvent(QKeyEvent* event) override;

private:
  // The details column, which holds the form, grows with the dialog
  // (mitcad#5610: it stayed at its least width, about 330 px, in a wide
  // dialog, the extra room going to the results): its share of the
  // split (ParameterForm::columnBeside) until the user drags the split's
  // handle. Logged "Library browser details width <w> of <split>" when it
  // changes.
  void splitDetails();
  QSplitter* m_split = nullptr;
  bool m_splitDragged = false;
  int m_loggedSplit = -1;
  // The size it opens at (libraryWindowSize, mitcad#6923), centered over its
  // window by QDialog; once it is shown, whole on its screen. Logged "Library
  // browser window opened at 1536x832 (default size), wholly on a screen"
  // ("kept size", "not wholly") and "Library browser window size kept:
  // 1300x800".
  void openAtSize();
  void settleOnScreen();
  bool m_sizeKept = false;
  QSize m_openedSize; // as it opened, invalid until it is on the screen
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
  // Its library_search: m_searchAnswer, without reading a design. A part
  // number (or the user's own ones) that the libraries' designs have to be
  // read for is searched for again outside this thread (m_searchReader),
  // and the tiles are listed anew when that answers.
  void readSearch();
  QString m_searchedText; // the words of m_searchAnswer
  // A word nobody has read as the nearest known one (mitcad#7929): the
  // words shown for it, as MitCad Cloud is asked for them; none given, the
  // words typed. MitCad Cloud is asked for those first: what it finds by
  // them stands (m_typedAnswer beside it), else it is asked for the others.
  void setCorrection(const QString& text, const CloudSearches& cloud);
  // What the Community catalogue is asked for now: the words and, of
  // another language, their English ones (mitcad#7930).
  const CloudSearches& cloud() const;
  CloudSearches m_typedCloud;
  QString m_correctedText;
  CloudSearches m_correctedCloud;
  bool m_cloudCorrected = false;
  QJsonObject m_typedAnswer; // the answer for the words typed, while corrected
  // The Community components read, best match first with their `match`
  // (library_match), under a search.
  QList<QJsonObject> matched(const QList<QJsonObject>& community) const;
  // Whether the Pro and Enterprise check box leaves none of an answer.
  bool noneListed(const QJsonObject& answer);
  // The answer of a search for the part number `text`; false for none found.
  // Those that the check box leaves out are not found.
  bool takeByNumber(const QString& text, const QJsonObject& answer);
  // The answer of the search shown with the designs read: listed anew when
  // it tells something else.
  void takeWhole(const QJsonObject& answer);
  // The tiles of m_searchAnswer, the first one (or the one the browser was
  // left at) selected.
  void showFound();
  // The same with the tile and the scroll position kept.
  void listAgain();
  SelectedDetails* m_searchReader = nullptr;
  // The grid's tiles from m_items, with the Community components' pictures
  // kept so far.
  QList<PickerPart> tileParts();
  // One tile; `toGet` as versionToGet's `known`.
  PickerPart tilePart(const QJsonObject& item, QHash<QString, QString>& toGet);
  // The last library_search's answer: a page of the Community catalog shows
  // its components with it (joinCommunity) rather than running
  // library_search again, which reads every library (mitcad#3997).
  QJsonObject m_searchAnswer;
  // m_items from that answer and the Community components read so far, by
  // the Source filter; then the grid's tiles and groups from them.
  void listItems();
  void listTiles();
  // A component of library_search's answer as an item of m_items, with the
  // id its library has in MitCad Cloud (`cloud_library`, mitcad#4192).
  QJsonObject installedItem(const QJsonObject& found) const;
  // The group shown goes to All components when it has none of the parts
  // listed next (the check box turned off in a group for subscribers).
  bool m_leaveEmptyGroup = false;
  // The tiles listed anew from the last library_search: the component
  // selected and the scroll position stay while it is still listed.
  // `followTile`: the group shown goes with the component selected.
  void relist(bool followTile);
  // The component selected (mitcad#7269): its name, version and votes at
  // once; its library's answer for it alone (componentQuestion) is read
  // outside this thread (m_reader, SelectedDetails.hpp), so that the tiles
  // and the selection are painted meanwhile, and then showDetails. Until
  // then the button is off. One read before shows at once.
  void select();
  void showSelected();
  // Asks for `item` at the version `rev`; `take` gets the item as it is
  // listed when the answer comes, and the answer, unless another selection
  // or version came first.
  void askDetails(const QJsonObject& item, const QString& rev,
                  const std::function<void(const QJsonObject& current, const QJsonObject& answer)>& take);
  void showDetails(const QJsonObject& item, const QString& rev, const QJsonObject& shown);
  // showVersion without what waited for it (SelectedDetails::settle).
  void showChosenVersion();
  // The details of a component that its library did not give.
  void showUnread(const QJsonObject& item);
  // No size, options, form or part of it, and the button off.
  void showNoSizes();
  // Inserts (or downloads) the selected component; one whose details are
  // still read as they come, unless another is selected first.
  void insertSelected();
  SelectedDetails* m_reader = nullptr;
  QTimer m_slowDetails; // says that they are being read, once that takes a while
  bool m_versionsWaited = false; // its versions come with the first answer
  // showForm's first answers, by the component, its version, its row and
  // the region that names it (mitcad#7833).
  QHash<QString, QJsonObject> m_formsRead;
  // The primary button (mitcad#6917): Download while a press gets a library
  // (itemToDownload), else Insert; `enabled` whether it can now, off in any
  // case while a library is downloaded. Logs "Library browser button:
  // Insert" ("Download"), with " (off)" while disabled, when that changes.
  // Off too, with the reason as its tip and after the state in the log,
  // for a version that needs a newer MitCad (neededMitcad).
  void setPrimary(bool enabled);
  // Why the version shown is neither got nor inserted (mitcad#7272):
  // "Example bolts needs MitCad 0.97.0 or newer."; "" for one that works.
  QString neededMitcad() const;
  // What a version of the component's library newer than `version` ("" not
  // of MitCad Cloud) waits for; "" for none.
  QString newerWaits(const QJsonObject& item, const QString& version) const;
  // The library's name for people, else its id.
  static QString libraryNameOf(const QJsonObject& item);
  // The Community component whose library a press gets, at the version
  // chosen: one whose library is not on this computer, or an installed one's
  // version not downloaded; empty when a press inserts.
  QJsonObject itemToDownload() const;
  // The button as wide with either text, so that nothing moves.
  void keepPrimaryWidth();
  // A library is downloaded, or Update runs: no other download, Insert or
  // Update starts. Turned on, the focus leaves the button pressed or the
  // details for the tiles (else Qt would put it on whatever comes next); off,
  // it goes back unless the user has moved it.
  bool busy() const { return m_fetching || m_libraryUpdate != nullptr; }
  void busyBegins();
  void busyEnds();
  // The primary button pressed.
  void primary();
  // After a Community library was fetched (mitcad#4070): that component of
  // the fetched library selected (by its key, its library's id, or its
  // library's address); false when it is not listed.
  bool selectFetched(const QJsonObject& wanted);
  void showVersion();
  // The chosen row's designation (following the Standard filter) under the
  // size (mitcad#949), and the button of its suppliers' articles
  // (mitcad#979), or of the user's own part numbers of a component without
  // sizes (mitcad#6168); RowDetails.hpp.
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
  // Modeled Threads (mitcad#6716) offered for a component whose design has
  // a cosmetic thread, off for each component selected anew; `answer`: its
  // library_show entry, or library_configure's answer for the size chosen.
  // Logged "Library browser modeled threads: offered, off" and "…: not
  // offered" when it changes, "…: on" when it is chosen.
  void offerThreads(const QJsonObject& answer);
  // The note under it for the size chosen now, once it is read; until then
  // as it was. Logged "Library browser threads: <the note>" and "…: none
  // stays cosmetic".
  void showThreadsNote();
  void partsEnabled();
  // Update (mitcad#6917): fetches every enabled source (mitcad#317); with
  // MitCad Cloud on, reads the Community catalogue and the versions of every
  // Community library on this computer again (checkCommunityLibraries) and
  // downloads the newest one of each that has a newer one
  // (planCommunityUpdate, downloadNextLibrary), one after another. Signed
  // out with something newer, it asks to sign in once. The daily download
  // limit used up and Cancel stop it; another failure does not. It ends in
  // finishUpdate with one report (cloudlibrary::updateReportText).
  // Logged "Library browser update: ...".
  void updateLibraries();
  struct LibraryUpdate;
  void readCatalogueAgain();
  void checkCommunityLibraries();
  void planCommunityUpdate();
  void downloadNextLibrary();
  void finishUpdate();
  // The progress window with Cancel; false when Update ended while it was
  // shown (its events are handled then).
  bool showUpdateProgress(const QString& text, int value, int maximum);
  void endUpdateProgress(LibraryUpdate& run);
  void cancelUpdate();
  std::shared_ptr<LibraryUpdate> m_libraryUpdate; // while it runs
  // The search again, the selected item kept when it is still listed.
  void refresh();
  void insert();
  // The selected library design's form at the version shown (mitcad#2691),
  // in place of the size when it has fields; false otherwise. `row`: the
  // row it starts with, "" the default one.
  bool showForm(const QJsonObject& item, const QString& rev, const QString& row);
  // The form's edits, taken in order: the form asked again with the values
  // tried, a refusal said in words and the edit taken back.
  void takeFormEdits();
  // The standard of the user's region that names the row `row` of the
  // component shown (mitcad#7833), "" for the row's first; and the form's
  // answer named so.
  QString regionStandard(const QString& row) const;
  // The form and the designation shown, named anew when another choice of
  // the grid's Standards filter names the size otherwise.
  void nameByRegion();
  QJsonObject askForm(const forms::Form* form);
  // The row the size or the form's values are (the designation's); with the
  // size chosen on the card, the one that came with the choice.
  QString currentRow() const;
  // The size chooser or the form shown, neither with the size on the card.
  void showSizes();
  // The size that comes with the component selected (mitcad#6923), where the
  // card starts: a link's row (`linkedRow`), the tile's, one that the search
  // names (rowOfSearch) or the one row starred in the component picker. Its
  // line in the details, "" for none. Logged "Library browser start size
  // M5x16 from the search" ("the link", "the tile", "a star").
  QString takeStartRow(const QJsonObject& item, const QJsonObject& table, const QString& linkedRow);
  bool m_onCard = false; // LibrarySizes::OnCard
  QString m_startRow;
  bool m_startChosen = false; // LibraryChoice::byHand (mitcad#6920)
  QString m_startOption;      // of the row only this option was chosen (FoundRow)
  // An item of the results the same after a new search.
  static QString itemKey(const QJsonObject& item);
  QPushButton* m_sources = nullptr;
  QPushButton* m_update = nullptr;
  QLineEdit* m_search = nullptr;
  QComboBox* m_license = nullptr;
  // The License filter (mitcad#7929): All, each license, No license.
  bool licenseListed(const QJsonObject& item) const;
  // Its choices: the licenses MitCad knows and those `found` beside them.
  void fillLicenses(const QStringList& found);
  // The choices listed now.
  QString m_licenseShown;
  QString m_sourceShown;
  bool m_pipesShown = false;
  // What License, Source and "Only components for pipes" leave out of
  // m_items, for the grid to count; how many of them License alone does.
  QJsonArray m_leftOut;
  int m_byLicense = 0;
  // The results as the part picker's grid (mitcad#418), keyed by itemKey.
  PartGrid* m_grid = nullptr;
  QStringList m_keys;
  QLabel* m_details = nullptr;
  // A Community component's votes and Report… (mitcad#1962), hidden for
  // any other component and while its library is fetched.
  ComponentVotes* m_votes = nullptr;
  void showVotesOf(const QJsonObject& item);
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
  QCheckBox* m_modeledThreads = nullptr;
  QString m_threadsOf; // the component it was offered for
  QString m_loggedThreads;
  KeptThreadsNote* m_threadsNote = nullptr;
  std::shared_ptr<ModeledThreadsPreview> m_threadsPreview;
  QRadioButton* m_copy = nullptr;
  // Download or Insert (setPrimary), the dialog's default button.
  QPushButton* m_primary = nullptr;
  QString m_primaryLogged;
  bool m_primaryCan = false;        // what setPrimary was asked for last
  // For the UI tests (uiPlacesLogged): "Library browser tile
  // <library>/<component> at x,y", the selected tile's middle in the main
  // window's coordinates, when it changes.
  void logTilePlace();
  QString m_loggedTile;
  QPointer<QWidget> m_pressed;      // the control the focus goes back to (busyEnds)
  QJsonArray m_items;
  QJsonObject m_shown; // library_show of the selected item at its version
  std::optional<LibraryChoice> m_choice;
  // A library design's form (mitcad#2691), shown in place of m_size.
  JsonRunner m_formQuery;
  ParameterForm* m_form = nullptr;
  bool m_withForm = false;
  componentform::LibraryEdit m_formEdit;
  QJsonObject m_formAnswer;
  QList<QJsonObject> m_formPending;

  // Community components in the one tree (mitcad#2776): MitCad Cloud's
  // catalogue is read page by page to its end (mitcad#6700,
  // cloud/CommunityCatalogue.hpp), for the search text the group shown
  // first; askCommunity asks for the page that is next, if any. Each page's
  // components join (joinCommunity) beside the installed ones, with their
  // library's name and the Community and Verified badges; the component
  // selected and what was chosen for it stay. A page that failed is logged
  // and asked for again at the next question. The Source filter: All
  // sources, Installed, My own, Community. Logged `Library browser:
  // Community catalog "<text>" in <group>` (", next page"), "Library
  // browser: <n> Community components" with each page, "Library browser:
  // Community catalog failed: <words>".
  void askCommunity();
  void joinCommunity();
  bool communityOn() const;
  // It is on and the Source filter lists its components.
  bool communityListed() const;
  // The components each group of the tree has beyond those read (the
  // service's counts); `parts`: the tiles of m_items. The counts hold the
  // libraries for subscribers whenever MitCad Cloud shows them, so with
  // their check box off the groups fill as the pages come.
  QList<PartGroupMore> communityToCome(const QList<PickerPart>& parts) const;
  // Another group shown: its components are asked for.
  void followGroup();
  // The groups' counts under the grid's Units and Standards filters
  // (mitcad#7833), asked when those changed or the catalogue is read again.
  // A service that does not count so leaves the groups to come without a
  // number, and is not asked again in this window.
  void followChoice();
  // The tiles again, where they were, when the numbers of the components to
  // come or the groups' places changed.
  void followCounts();
  // MitCad's Pro and Enterprise libraries (mitcad#6093): shown at all only
  // while MitCad Cloud says so (CloudCommunity::subscriberLibrariesShown,
  // asked as the window opens, with Update and after a sign-in). Hidden:
  // no check box, no badge, no version for subscribers that is not on this
  // computer and no word of subscriptions; a version on this computer is
  // listed as any other. Shown: "Show Pro and Enterprise libraries" (off at
  // first, kept in libraryBrowser/showSubscriberLibraries) lists them, the
  // catalogue's and those on this computer (mitcad#7159), and the badges are
  // on the tiles and the details' picture. Logged "Library browser: Pro and
  // Enterprise libraries shown" ("hidden") and "... listed" ("not listed").
  void followSubscriberLibraries(bool shown);
  // The switch and the check box now.
  cloudlibrary::SubscriberLibraries subscribers() const;
  // Piping Component's filter; null in Insert from Library. A component of a
  // library on this computer goes on a pipe when library_search says so
  // (`pipe_ends`); of one in the catalogue only its groups and tags are known.
  // Logged "Library browser: only components for pipes" ("all components").
  QCheckBox* m_pipes = nullptr;
  bool onlyPipes() const;
  // The settings of where the window was left.
  QString placeKey() const;
  // Whether the catalogue's are listed now.
  bool subscriberListed() const { return subscribers().fromCatalogue(); }
  // The access level of the version that an installed component's tile
  // inserts (cloudlibrary::accessToInsert); `known`: as versionToGet's.
  QString accessToInsert(const QJsonObject& item, QHash<QString, QString>& known);
  // The level listItems found for an item (its `level`), else its version's
  // on this computer.
  static QString listedAccess(const QJsonObject& item);
  // The versions of `library` were read: the tiles listed anew when that
  // changes the level of one of its components, listed or not.
  void followLevels(const QString& library);
  // The installed components that the cleared check box leaves out of
  // m_items. MitCad Cloud is asked about their libraries as about the listed
  // ones, so that selecting it has nothing to ask of them.
  QJsonArray m_hiddenItems;
  // The library's versions that may be told of (cloudlibrary::shownVersions).
  QList<cloudlibrary::LibraryVersion> cloudVersions(const QString& library) const;
  // The badge of an access level, "" while hidden.
  QString levelOf(const QString& access) const;
  QCheckBox* m_subscriber = nullptr;
  bool m_subscribersShown = false;
  bool m_subscriberStale = false; // changed while a library was fetched
  CloudCommunity* m_cloud = nullptr;
  QComboBox* m_source = nullptr;
  cloudlibrary::CommunityCatalogue m_catalogue;
  // followChoice: the choice the counts are asked for, by its names, "" none
  // yet; how many components of each group it shows, by the group's path;
  // and whether the service counts under a choice, as far as known.
  QString m_countsOf;
  QString m_regionNamed; // regionStandard of the row that showRowDetails showed
  QHash<QString, int> m_shownCounts;
  bool m_choiceCounted = true;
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
  // The files of the pictures asked for of the tiles in sight and of the
  // component selected: asked for first once MitCad Cloud, which had
  // refused more pictures for a while, may be asked again (mitcad#7304).
  QSet<QString> picturesInSight() const;
  // A Community component of any version, by its library's id there.
  static QString componentKey(const QString& library, const QString& component);
  QString cloudDetails(const QJsonObject& item) const;
  void askVersions(const QJsonObject& item);
  void showCloudVersions(const QJsonObject& item);
  // Download on one (mitcad#6917: without a question, the button says it and
  // the details name the size): the sign-in when there is no account, the
  // fetch from MitCad Cloud (said in the details while it runs), the search
  // again and the fetched component selected as an installed one to
  // configure.
  void getCommunityLibrary(const QJsonObject& item);
  LibraryPreviews* m_previews = nullptr;
  QHash<QString, QString> m_previewFiles; // pictureKey -> picture file
  QHash<QString, QString> m_lastPictures; // a Community component's itemKey -> the picture that came last
  QHash<QString, QString> m_askedPictures; // componentKey -> the picture file asked for last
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
  // picture (showNotDownloaded), and Download gets it as a Community
  // component's, then selects it as installed. A kept version is never
  // downloaded again.
  void fillVersions(const QJsonObject& item, bool newest);
  // The version chosen by hand for the component selected (mitcad#6917):
  // it stays chosen when the results are listed again, after Update or a
  // failed download too. None while Version has the one it chooses by
  // itself; forgotten with the selection.
  struct ChosenVersion {
    QString key; // itemKey, "" none
    QString rev; // "" while not downloaded
    QString version;
  };
  ChosenVersion m_chosenVersion;
  void rememberVersion();
  // Its row in Version, -1 without one.
  int chosenVersionIndex(const QJsonObject& item) const;
  void showNotDownloaded(const QJsonObject& item);
  // The Community component of an installed one at `version`: the
  // catalogue's (asked per library once, askCatalogueOf), else made from
  // the installed item.
  QJsonObject cloudItemOf(const QJsonObject& item, const QString& version) const;
  void askCatalogueOf(const QString& library);
  // One page of it, then the next; `subscriber` as at the first.
  void askCataloguePage(const QString& library, bool subscriber, const QString& cursor);
  void askPreview(const QJsonObject& cloudItem, bool again = false);
  // A page of askCatalogueOf's answer, and the pages after it.
  void askCataloguePage(const QString& library, const QString& cursor);
  // The library's versions asked of MitCad Cloud (once at a time), whether
  // or not one of its components is selected.
  void askVersionsOf(const QString& library);
  void learnVersions(const QString& library, const QJsonObject& answer);

  // The tiles' pictures (mitcad#6793): the tile of an installed component
  // shows the picture of the version that Version chooses by itself, so a
  // newer version's catalogue picture while that one is not downloaded. As
  // the tiles are listed, the versions of their Community libraries are
  // asked (once per window; Update asks again), then the catalogue's
  // entries of a library that has such a version, then those pictures;
  // nothing else is downloaded. Until a picture has come, and when it
  // cannot, the tile keeps the picture of the version on this computer; the
  // ones that came are changed in place (PartGrid::setPictures). A version
  // chosen by hand changes the details only. Logged "Library browser
  // pictures changed: <n> tile(s); current <library>/<component>, group <g>,
  // scrolled <v>", and the details' "Library browser details picture of
  // <library>/<component>: version <v>, <w>x<h>".
  void askNewerPictures();

  // The curated groups of the Community libraries on this computer
  // (mitcad#6930): the core lists their components in them by the placement
  // kept beside each library's clone. It is read as a library is got and,
  // once per window, as the window reads the catalogue; Update reads it
  // again. When one changed, the tiles are listed anew (showPlacements): the
  // component selected stays as it is with what was chosen for it, and the
  // group shown goes where it is now. A reading that failed changes nothing
  // and is only logged. Logged "Library browser: the groups of <library>
  // changed" and "Library browser: groups of <library> not read: <words>".
  void askPlacements(const QStringList& libraries);
  void showPlacements();
  QSet<QString> m_placementsAsked;
  int m_placementsPending = 0;
  bool m_placementsChanged = false;
  // The groups that the curators moved (cloudlibrary::movedGroups) and that
  // no library on this computer has at their old place any more, of those
  // that are starred, shown or to be shown again: old key -> key now.
  QHash<QString, QString> movesToFollow();
  // Before the tiles `parts` are listed: the stars and the group shown go
  // with those groups, the latter when there is something in it. Logged
  // "Library browser group <old> moved to <new>".
  void followMovedGroups(const QList<PickerPart>& parts, const QList<PartGroupMore>& more);
  // The groups of the libraries on this computer whatever the search and
  // the filters, read when movesToFollow needs them first.
  std::optional<QSet<QString>> m_groupsHere;
  bool m_followTile = false; // showPlacements: the group shown goes with the tile
  // The version not on this computer that the item's tile stands for, ""
  // none; `known`: those of the libraries looked up already.
  QString versionToGet(const QJsonObject& item, QHash<QString, QString>& known);
  // Whether the catalogue's answers have the component at that version.
  bool catalogued(const QString& library, const QString& component, const QString& version) const;
  static QString pictureKey(const QString& library, const QString& component, const QString& version);
  // The version a Community component's catalogue picture is of: the
  // catalogue's, not one chosen by hand.
  static QString pictureVersion(const QJsonObject& cloudItem);
  // The kept picture of a Community component, "" none.
  QString pictureOf(const QJsonObject& cloudItem) const;
  // cloudDetails in the details.
  void showCloudDetails(const QJsonObject& cloudItem);
  // library_info's last answers, kept while they are asked again so that
  // the tiles stay as they are meanwhile.
  QHash<QString, QList<cloudlibrary::LibraryVersion>> m_versionsRead; // by library
  QHash<QString, QJsonArray> m_keptVersions; // library_show's versions, by the library's address
  QSet<QString> m_tileVersionsAsked;
  QSet<QString> m_picturesAsked;  // pictureKeys asked for the tiles, since the last Update
  bool m_picturesAgain = false;   // after Update: kept ones asked again too
  bool m_communityListed = false; // the catalogue has answered in this window
  bool m_catalogueFailed = false; // its last question got no answer
  QString m_detailsPicture;       // the picture last logged of the details
  QString m_detailsBadges;        // the badges last logged of the details
  // The libraries of MitCad's own by library_info's answers (mitcad#7305),
  // for a component that the catalogue's answers do not have (cloudItemOf).
  QSet<QString> m_official;
  // The badges under the names of the Community components' tiles, for the
  // UI tests: "Library browser tile badges: <library>/<component>
  // "MitCad", …"; the details' "Library browser details badges of
  // <library>/<component>: MitCad".
  void logBadges(const QList<PickerPart>& parts) const;
  // The Community library's id of an item: a catalogue component's
  // library, an installed one's `cloud_library`; "" none.
  static QString cloudLibraryOf(const QJsonObject& item);
  // The version the Version row has chosen of a Community library (one
  // not downloaded too), else the item's.
  QString chosenCloudVersion(const QJsonObject& item) const;
  // A web page's link to a component (mitcad#6182): while it is set, its
  // component is listed also when the catalogue's pages so far or the newest
  // version on this computer lacks it (addLinkedItem), shown at the link's
  // version (linkedVersionOf) and with the link's row, until the user
  // chooses another version (m_linkedPinned). Logged "Library browser
  // opened from a link: <library>/<component> version 1.0.0, size M5x16,
  // copy".
  void openLinked(const cloudlibrary::LinkedComponent& linked);
  bool isLinked(const QJsonObject& item) const;
  void addLinkedItem();
  // The link's component read from its version on this computer; empty
  // when that version is not here.
  QJsonObject keptLinkedItem() const;
  void selectLinked();
  // "" for another component, or once another version was chosen.
  QString linkedVersionOf(const QJsonObject& item) const;
  QString linkedRowOf(const QJsonObject& item) const;
  std::optional<cloudlibrary::LinkedComponent> m_linked;
  bool m_linkedPinned = false;
  bool m_linkedPending = false; // selected on the first listing
  QJsonArray m_kept; // library_show's versions of the selected installed item; none while they are read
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
  // The window's community of MitCad Cloud, null where MitCad Cloud is not
  // available (mitcad#4192): while it is on, Check for Newer Versions asks
  // it for the versions of
  // the parts' Community libraries (nothing downloaded); a newer one is
  // named in Status and listed in Version as not downloaded, and choosing
  // it asks, then gets it (as Insert from Library's Get Library does). Get
  // Missing Libraries gets the versions the design uses from it
  // (mitcad#6099), after a sign-in, which turns it on.
  void setCommunity(CloudCommunity* cloud);

private:
  struct Part {
    QJsonObject part;   // from the query
    QJsonObject shown;  // library_show of the library (versions)
    // library_show at the design's version of a git library when `shown` does
    // not list it, an error when it is not on this computer; else empty.
    QJsonObject recorded;
    QString rev;        // the chosen version (full id)
    QString config;     // the chosen row
    bool newer = false; // a newer version can be chosen than `rev`
  };
  void load(int index);
  void selectPart();
  void versionChosen();
  void showChanges();
  // What Show Changes lists, then the lines `left`.
  void listChanges(const QStringList& left);
  void checkNewer();
  // Choose Newest for All (mitcad#8203): every linked component's version
  // set to the newest that this MitCad can use, its configuration row kept,
  // and the changes listed with each component left as it is and why. Newer
  // versions of the Community library that are not downloaded are asked for
  // once and got first; nothing changes in the design before Update.
  void chooseNewest();
  void chooseNewestHere(); // of the versions on this computer
  // The button on while a component has a newer version it can choose, its
  // tooltip saying why it is off.
  void offerNewest();
  // Why the component does not follow its library here, in Status's words;
  // "" when it does.
  QString keptBecause(const Part& part) const;
  // The newest version on this computer that this MitCad can use; "" none.
  static QString newestHere(const Part& part);
  // Why the version `rev` cannot take the component's place with its row
  // kept; "" when it can.
  static QString lacking(const Part& part, const QString& rev);
  // What the component's Community library has newer in MitCad Cloud, as
  // Check for Newer Versions read it.
  cloudlibrary::NewerVersions newerInCloud(const Part& part) const;
  // That a newer version waits for a newer MitCad (mitcad#7272); "" none.
  QString waitsFor(const Part& part) const;
  // Check for Newer Versions' one warning: the libraries it could not fetch
  // or did not ask for, each with the reason (mitcad#6204).
  void warnNotChecked(const QStringList& libraries);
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
  QPushButton* m_newest = nullptr;
  bool m_loading = false;

  // A part of a Community library (mitcad#4192): its library's id in MitCad
  // Cloud ("" for another library, or while MitCad Cloud is off), and a
  // version of it got when it is chosen.
  QString cloudLibraryOf(const Part& part) const;
  void getVersion(int index, const QString& version);
  // Asks to sign in for getting `library`; true when signed in after it.
  bool signInFor(const QString& library, const cloudlibrary::LibraryVersion& version);
  // A version of a Community library the design uses that is not on this
  // computer (mitcad#6099).
  struct CommunityVersion {
    QString library; // its id in MitCad Cloud
    QString version; // "0.2.0"; "" when the design records no label
    QString rev;     // the commit the design records; "" for a newer version
  };
  // The part's library, or for a linked part the version it uses, is not on
  // this computer. A git library's fetch brings every version, a Community
  // library's one.
  static bool missing(const Part& part);
  // Why the version `rev` of the part's library ("" the chosen one) is not
  // used here (mitcad#7272): it needs a newer MitCad; "" for one that works.
  static QString neededMitcad(const Part& part, const QString& rev = QString());
  // The part's library by its manifest's name, else its id.
  static QString libraryNameOf(const Part& part);
  // Version goes back to the part's own, the reason under Changes.
  void keepVersion(const QString& reason);
  // Gets the versions one after another, then shows the parts again and
  // calls `done` with what failed (`failures` so far, those of the git
  // libraries among them).
  void getCommunity(QList<CommunityVersion> wanted, QStringList failures,
                    std::function<void(const QStringList& failures)> done);
  void loadAll();
  // Pro and Enterprise libraries (mitcad#6093) as in Insert from Library:
  // while MitCad Cloud does not show them, neither Status nor Version tells
  // of a version for subscribers or of a subscription. The last answer
  // stands as the window opens; Check for Newer Versions and a sign-in ask
  // again.
  void followSubscriberLibraries(bool shown);
  QList<cloudlibrary::LibraryVersion> cloudVersions(const QString& library) const;
  bool m_subscribersShown = false;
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
  // Cancels a library being sent, else closes.
  void reject() override;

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
  // version was sent before, its components' 3D views made (mitcad#8141,
  // library/LibrarySending.hpp). Meanwhile Close is Cancel, as Esc is:
  // nothing is sent then, and the dialog stays.
  void send(const QString& dir);
  void submit(const QString& dir, const QString& id, const QString& name);
  void showSent(const QString& id, const QString& name, const QJsonObject& answer);
  void showCanceled(const QString& name);
  void cancelSending();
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
  QPushButton* m_close = nullptr;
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
  LibrarySending* m_sending = nullptr;
  QString m_sendingName;
  // Which Publish an answer belongs to: a canceled one's comes too late.
  int m_turn = 0;
};

} // namespace mitcad
