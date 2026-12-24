// SPDX-License-Identifier: MIT
#pragma once

// The add card of the Start page's groups (mitcad#2336, app/COMMANDS.md
// "The Start tab"): a group's add row opens it in the right column (not a
// dialog), set up for what is made there:
//
//   Projects (Add Project…)  three ways side by side: New (a name and the
//                            location of its folder), Open a Folder (an
//                            existing project folder, checked as it is
//                            chosen), Clone from a Git Remote (the address,
//                            checked as it is typed, and the location); the
//                            author that goes into every version
//   New Public Project…      the name, the folder (preset to where the add
//                            row was), the license (the accepted list, what
//                            it allows in words) and one line that it is
//                            public from the first save
//   New Private Project…,    the name and the folder; an organization's
//   an organization's        with its storage's warning when it is nearly
//                            full
//
//   Publish Design to       a cloud group's card in its publish form
//   MitCad Cloud…           (mitcad#2480): titled "Publish “Bench” to
//                           MitCad Cloud" with the line that a copy becomes
//                           a project of its own while the design here
//                           stays as it is; Name the design's, Folder,
//                           License and Tags as for a new project, and the
//                           publication's Description and Category (the
//                           gallery's, mitcad#2487); Publish makes the
//                           project from the design's copy
//                           (CloudSpaces::publishDesign) with its tags and
//                           publishes it to the Community gallery at once,
//                           with the design's preview and a 3D view
//                           (CloudSpaces::publish, PublicationFiles.hpp)
//
//   Move Project to         a cloud group's card in its move form
//   MitCad Cloud…           (mitcad#2486): titled "Move the project “Lamp”
//                           to MitCad Cloud"; what goes (the designs with
//                           their folders and their count, the other files
//                           that stay on this computer, a git remote's
//                           note; a project without a design refused in
//                           words); Name, Folder, License and Tags as for a
//                           new project; the newest version of each design
//                           or all saved history, and one project or a
//                           project per folder with their counts; Move
//                           moves it (CloudSpaces::moveLocal) with its tags
//
// The move and publish forms have a Group (My public projects and each
// organization's space where the account is an Editor or a Manager,
// spaces::targetGroups; My public projects first): another group reads its
// folders into Folder, shows License only for My public projects and the
// organization's private note otherwise, and the project goes there.
//
// The first field has the keyboard; Enter makes it, except in Tags, where
// it only takes the offered tag while the offers show (owner 26.11.2026:
// Enter after the tags published a design); Cancel returns the column to
// what it showed. A name already in the folder is refused in
// place, under the name. File › New Project… opens it with Add Project's
// New, New Project in MitCad Cloud… with New Public Project…, Publish
// Design to MitCad Cloud… with My public projects' publish form, Move
// Project to MitCad Cloud… with its move form (MainWindow).
//
// The publish form's Suggest with AI (mitcad#2609, cloud/PublishSuggest.hpp)
// beside Description, shown only while the chat's agent takes a message:
// it shows the chat with a message whose context tells the agent the
// design, the form and the gallery's categories; the agent asks the user
// one short question and fills the form through live MCP's
// cloud_publish_suggest (fillSuggestion), which leaves the note "Filled in
// by the AI: check it before you publish." under the form until a field is
// edited. Nothing is published until Publish is pressed.
//
// Logs for UI tests: "Start page add card: New Public Project in Workshop"
// ("Add Project (new)", "(open)", "(clone)"), "Start page add card:
// Publish Bench.mitcad to My public projects", "Start page add card
// refused: <words>", "Start page add card: made <name>", "Start page add
// card: published <name>", "Start page add card categories: Tools |
// Household", "Start page add card: Bench in the gallery as p1" ("not in
// the gallery: <words>"), "Start page add card: Move Lamp to My public
// projects", "Start page add card move: 1 designs in 1 folders, 2 other
// files stay: parts/shade.mitcad", "Start page add card: moving Lamp as
// Lamp (one project, the newest versions)", "Start page add card: moved
// Lamp", "Start page add card: Enter in Tags kept the card open", "Start
// page add card: canceled", "Start page add card group: Example Machines
// (folders: Drivetrain)", "Start page add card: Suggest with AI shown"
// ("hidden"), "Start page add card: AI suggestion asked", "Start page add
// card: AI filled title, description, tags, category (2 extra
// categories)", "Start page add card: AI suggestion refused: <words>",
// "Start page add card: AI note gone after an edit", the places "Start
// page add card <what> at x,y" (suggest too)
// (way New, way Open a Folder, way Clone from a Git Remote, name, address,
// group, folder, license, tags, description, category, create, cancel, browse,
// more, newest, history, one project, per folder, move row <path>).

#include <functional>

#include <QJsonObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "../cloud/SpaceData.hpp"

class QAbstractButton;
class QComboBox;
class QCompleter;
class QLabel;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QRadioButton;
class QStringListModel;
class QTimer;

namespace mitcad {

namespace agent {
class PublishInstructionsChoice;
}

class CloudCommunity;
class CloudSpaces;
class RemoteTask;

class StartAddCard : public QWidget {
  Q_OBJECT

public:
  // Add Project's ways.
  enum class Way { New, Open, Clone };

  struct Host {
    // The window's cloud spaces (the cloud groups' cards).
    std::function<CloudSpaces*()> spaces;
    // The Community gallery (the publish form's categories, mitcad#2487).
    std::function<CloudCommunity*()> community;
    // A new project made on this computer (create_project's answer): it
    // opens as the window's project.
    std::function<void(const QString& root, const QJsonObject& answer)> made;
    // A clone made: it opens as the window's project.
    std::function<void(const QString& root)> cloned;
    // An existing folder opened as a project (Open Project's way).
    std::function<void(const QString& folder)> openFolder;
    // More Options…: the New Project dialog (a new git remote, a shared
    // folder, the local settings), the card closed first.
    std::function<void()> moreOptions;
    // The card closes (Cancel, or made): the column as it was.
    std::function<void()> closed;
    // Its controls moved.
    std::function<void()> placesChanged;
    // Suggest with AI (mitcad#2609): whether the chat's agent takes a
    // message now; the agent looked for when the publish form shows (as the
    // chat panel does when it opens); the chat shown with the message
    // (`text` in the chat, `context` for the agent).
    std::function<bool()> aiReady;
    std::function<void()> aiCheck;
    std::function<void(const QString& text, const QString& context)> aiSuggest;
  };

  // The publish form's design and what follows it (mitcad#2480).
  struct Publish {
    QString design; // the saved design file whose copy goes
    // An untitled design's file staged for it (owner 26.11.2026), in a
    // folder of its own: the card says the design is saved in MitCad Cloud,
    // and Publish names the file after the project before it goes.
    bool untitled = false;
    // The copy is a project of its own: its name, where it is for people
    // ("My public projects › Garden"), whether it is public, the
    // service's project and a failure of its tags in words ("" none); then
    // its publication in the gallery (mitcad#2487: the service's answer,
    // empty when it was not made) and why it was not ("" made or not
    // tried).
    std::function<void(const QString& name, const QString& where, bool publicCopy, const QJsonObject& project,
                       const QString& tagsError, const QJsonObject& publication, const QString& publishError)>
        published;
    // Cancel.
    std::function<void()> canceled;
  };

  // The move form's local project and what follows it (mitcad#2486).
  struct Move {
    QString root;      // the local project's folder
    QString name;      // its shown name ("" its folder's)
    QString remoteUrl; // its git remote's address ("" none)
    bool hasHistory = false; // it keeps versions: All saved history offered
    // Moved: the new project's name, where it went for people ("My public
    // projects › Garden"), whether it is public, the projects made (above
    // one: a project per folder, in a folder named `name`), the one
    // project's create_project answer (its "root" the working copy) and a
    // failure of its tags in words ("" none).
    std::function<void(const QString& name, const QString& where, bool publicCopy, int made,
                       const QJsonObject& answer, const QString& tagsError)>
        moved;
    // Cancel.
    std::function<void()> canceled;
  };

  explicit StartAddCard(Host host, QWidget* parent = nullptr);
  ~StartAddCard() override;

  // The card for `group`, adding into `parentId` ("" the group's top);
  // Add Project's `way`.
  void showFor(const spaces::Group& group, const QString& parentId, Way way = Way::New);
  // The publish form of a cloud group's card (mitcad#2480), adding into
  // the group's top.
  void showPublish(const spaces::Group& group, Publish publish);
  bool publishing() const { return !m_publish.design.isEmpty(); }
  // The move form of a cloud group's card (mitcad#2486), adding into the
  // group's top.
  void showMove(const spaces::Group& group, Move move);
  bool movingProject() const { return !m_move.root.isEmpty(); }
  const spaces::Group& group() const { return m_group; }
  // Its controls' places for the logs.
  void addPlaces(QStringList* lines) const;
  // Its title and its primary button (Create, Publish, Move), which the
  // Start page scrolls into sight when the card opens or its buttons move.
  QWidget* titleWidget() const;
  QWidget* primaryButton() const;
  // Suggest with AI (mitcad#2609): its button shown while the publish form
  // shows and the chat's agent takes a message (again when that changes).
  void updateSuggest();
  // cloud_publish_suggest's fill of the publish form (only the fields
  // given), with the note under the form; its answer, or the refusal in
  // `error` (nothing changed).
  QJsonObject fillSuggestion(const QJsonObject& arguments, QString* error);

private:
  void build();
  // The card's fields for `group` (showFor and showPublish).
  void fill(const spaces::Group& group, const QString& parentId, Way way);
  void publish();
  // The publish form's second step (mitcad#2487): the copy `project` made,
  // its publication in the gallery with its pictures and 3D view.
  void publishMade(const Publish& request, const QString& name, const QString& where, bool publicCopy,
                   const QJsonObject& project, const QString& tagsError, const QJsonObject& words);
  // The publish form's end: the card closed (while it is still this
  // form) and what follows it told.
  void publishEnded(const Publish& request, const QString& name, const QString& where, bool publicCopy,
                    const QJsonObject& project, const QString& tagsError, const QJsonObject& publication,
                    const QString& publishError);
  // The gallery's categories read into the publish form's Category.
  void readCategories();
  // The move and publish forms' Group (mitcad#2486): the groups listed,
  // another chosen, its folders read into Folder, and the rows that differ
  // by group shown.
  void fillGroups();
  void chooseGroup(int index);
  void fillFolders();
  void showGroupRows();
  void move();
  // The move form's list and choices for m_move (hidden while not moving).
  void fillMove();
  void setWay(Way way);
  void update();
  void create();
  void cancel();
  void refuse(const QString& text, bool underName);
  void checkAddress();
  void checkFolder();
  void browse(QLineEdit* field);
  QString localFolder() const;
  QString author() const;
  void setBusy(bool busy);
  // Suggest with AI pressed: the chat asked (mitcad#2609).
  void suggest();
  // The note under the form after a fill, gone once a field is edited.
  void showSuggestNote(bool on);

  Host m_host;
  Publish m_publish; // the publish form's ("" design: not it)
  Move m_move;       // the move form's ("" root: not it)
  spaces::Group m_group;
  QString m_parentId;
  Way m_way = Way::New;
  bool m_busy = false;
  QLabel* m_title = nullptr;
  QLabel* m_subtitle = nullptr;
  // The publish form's line under the subtitle (mitcad#2777): made at once,
  // with no review, unlike Submit to Community Library.
  QLabel* m_reviewNote = nullptr;
  // The parts that keep their own licence (mitcad#6093), hidden for none.
  QLabel* m_partsNote = nullptr;
  QWidget* m_ways = nullptr;
  QAbstractButton* m_wayNew = nullptr;
  QAbstractButton* m_wayOpen = nullptr;
  QAbstractButton* m_wayClone = nullptr;
  QWidget* m_nameRow = nullptr;
  QLineEdit* m_name = nullptr;
  QLabel* m_nameProblem = nullptr;
  QWidget* m_addressRow = nullptr;
  QLineEdit* m_address = nullptr;
  QWidget* m_openRow = nullptr;
  QLineEdit* m_openFolder = nullptr;
  QPushButton* m_openBrowse = nullptr;
  QWidget* m_locationRow = nullptr;
  QLineEdit* m_location = nullptr;
  QPushButton* m_browse = nullptr;
  // A cloud project's tags (mitcad#2355), with the service's suggestions.
  QWidget* m_tagsRow = nullptr;
  QLineEdit* m_tagsField = nullptr;
  QLabel* m_tagsWords = nullptr;
  QCompleter* m_tagsCompleter = nullptr;
  QStringListModel* m_tagsModel = nullptr;
  QTimer* m_tagsDelay = nullptr;
  // The publish form's publication (mitcad#2487): its description and the
  // gallery's category; what it is doing while it publishes.
  QWidget* m_descriptionRow = nullptr;
  QPlainTextEdit* m_description = nullptr;
  QWidget* m_categoryRow = nullptr;
  QComboBox* m_category = nullptr;
  // Suggest with AI beside Description, and its note under the form
  // (mitcad#2609); m_filling while a suggestion fills the fields.
  QPushButton* m_suggest = nullptr;
  QLabel* m_suggestNote = nullptr;
  bool m_filling = false;
  QLabel* m_progress = nullptr;
  QLabel* m_check = nullptr;       // the address's check, under the address
  QLabel* m_folderCheck = nullptr; // the opened folder's check, under the folder
  QWidget* m_folderRow = nullptr;
  QWidget* m_groupRow = nullptr;
  QComboBox* m_groupChoice = nullptr;
  QVector<spaces::Group> m_groups; // the Group's, in its order
  QLabel* m_privateNote = nullptr; // an organization's, in the Group's forms
  QComboBox* m_folder = nullptr;
  QWidget* m_licenceRow = nullptr;
  QComboBox* m_licence = nullptr;
  QLabel* m_licenceWords = nullptr;
  QLabel* m_publicNote = nullptr;
  QLabel* m_warning = nullptr;
  // The publish form's instructions for AI assistants (mitcad#5776): each
  // scope included only when checked, with a preview of what goes.
  agent::PublishInstructionsChoice* m_instructions = nullptr;
  QWidget* m_authorRow = nullptr;
  QLineEdit* m_authorName = nullptr;
  QLineEdit* m_authorEmail = nullptr;
  QLabel* m_problem = nullptr;
  QPushButton* m_cancel = nullptr;
  QPushButton* m_create = nullptr;
  QPushButton* m_more = nullptr; // Add Project's More Options…
  // The move form (mitcad#2486): what goes above the name, the choices
  // below the license.
  QWidget* m_moveList = nullptr;
  QLabel* m_moveCount = nullptr;
  QListWidget* m_moveDesigns = nullptr;
  QLabel* m_moveOthers = nullptr;
  QLabel* m_moveRemote = nullptr;
  QWidget* m_moveChoices = nullptr;
  QRadioButton* m_moveNewest = nullptr;
  QRadioButton* m_moveHistory = nullptr;
  QWidget* m_moveSplit = nullptr;
  QRadioButton* m_moveOne = nullptr;
  QLabel* m_moveOneWords = nullptr;
  QRadioButton* m_movePerFolder = nullptr;
  QLabel* m_movePerFolderWords = nullptr;
  QLabel* m_movePartsLine = nullptr;
  QStringList m_moveDesignPaths;     // the designs that go
  QVector<spaces::Part> m_moveParts;   // a project per folder's parts
  QTimer* m_checkDelay = nullptr;
  QPointer<RemoteTask> m_task;
  QPointer<RemoteTask> m_checking;
  QString m_checkedUrl;
};

} // namespace mitcad
