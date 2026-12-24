// SPDX-License-Identifier: MIT
#pragma once

// A cloud project's management card on the Start page (mitcad#2363,
// mitcad#2387): at the top of the project's view, under its breadcrumb.
// Its name, licence and Public/Private; its tags as chips with a pencil
// that edits them in place (the tags in use offered as typed); its
// description with a pencil that edits it in place (mitcad-cloud#55); its
// state ("Draft" from its first save, "Published 24 Nov 2026 · View in
// Community") and Publish…, which opens the publication's fields in the
// card itself: title, description (the project's), tags, category (the
// gallery's), the pictures (each design's preview made on save) and the 3D
// view (each design's .glb file, made on a worker thread when Publish is
// pressed, joined into one by the core), then Publish. It also keeps the
// designs' tags as the project's public page lists them, for the design
// cards (design(), setDesignTags()). Publish…'s Suggest with AI beside
// Description (mitcad#2609) works as the add card's (StartAddCard.hpp).
//
// Logs for the UI tests: "Start page project card: <name>; tags a | b;
// draft|published", "Start page project card tags: a | b", "Start page
// project card description: <text>|none", "Start page publish: shown",
// "Start page publish description: <text>|none", "Start page publish
// categories: a | b", "Start page publish: 3D view of <n> designs", "Start
// page publish: made <short id>", "Start page publish refused: <words>",
// "Start page project card: Suggest with AI shown" ("hidden"), "Start page
// project card: AI suggestion asked", "Start page project card: AI filled
// title, tags (1 extra category)", "Start page project card: AI suggestion
// refused: <words>", "Start page project card: AI note gone after an
// edit", and the places "Start page project card tags edit at x,y" (tags field,
// description edit, description field, description save, publish, publish
// send, publish cancel, view published).

#include <functional>
#include <memory>

#include <QJsonObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../cloud/SpaceData.hpp"

class QComboBox;
class QCompleter;
class QHBoxLayout;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QPushButton;
class QStringListModel;
class QTemporaryDir;
class QTimer;
class QToolButton;

namespace mitcad {

class CloudCommunity;
class CloudSpaces;

class StartProjectCard : public QWidget {
  Q_OBJECT

public:
  struct Host {
    std::function<CloudSpaces*()> spaces;
    std::function<CloudCommunity*()> community;
    // The service's address (a publication's page is <service>/m/<short id>).
    std::function<QString()> service;
    // Opens a page of MitCad Cloud in the browser (a publication's).
    std::function<void(const QString& url)> openUrl;
    // The card changed its size or places (the page logs its places).
    std::function<void()> placesChanged;
    // The designs' tags were read (the page shows them on the design cards).
    std::function<void()> designsChanged;
    // Suggest with AI (mitcad#2609), as the add card's
    // (StartAddCard::Host): whether the chat's agent takes a message now,
    // the agent looked for when Publish… opens, the chat shown with the
    // message.
    std::function<bool()> aiReady;
    std::function<void()> aiCheck;
    std::function<void(const QString& text, const QString& context)> aiSuggest;
    // Publish…'s form closed: the chat it showed goes again.
    std::function<void()> aiDone;
  };

  explicit StartProjectCard(Host host, QWidget* parent = nullptr);

  // The cloud project shown: its id and, when it is on this computer, its
  // working copy's folder (the designs' previews are looked for there).
  void showProject(const QString& projectId, const QString& root);
  // The same project again, as MitCad Cloud's listing changed.
  void refresh();
  QString projectId() const { return m_projectId; }
  // Its working copy's folder ("" a project not on this computer).
  QString root() const { return m_root; }
  // The design at `path` (absolute, in the working copy) as the project's
  // public page lists it; nullptr when it is not listed (yet).
  const spaces::Design* design(const QString& path) const;
  // A design's tags as saved from its card.
  void setDesignTags(const QString& fileId, const QStringList& tags);
  // The places of its controls, as the page logs them.
  void addPlaces(QStringList* lines) const;
  // Publish…'s form is open (mitcad#2609: cloud_publish_suggest fills it).
  bool publishOpen() const;
  // Suggest with AI's button shown while Publish… is open and the chat's
  // agent takes a message (again when that changes).
  void updateSuggest();
  // cloud_publish_suggest's fill of Publish…'s form (only the fields
  // given), with the note under the form; its answer, or the refusal in
  // `error` (nothing changed).
  QJsonObject fillSuggestion(const QJsonObject& arguments, QString* error);

private:
  void fill();
  void readPublished();
  void editTags(bool on);
  void saveTags();
  void editDescription(bool on);
  void saveDescription();
  void showPublish(bool on);
  // A publication's tags and description kept as the project's too.
  void keepPublishedWords(const QString& projectId, const QJsonObject& fields);
  void sendPublication();
  // The designs of the working copy (absolute paths, at most 24) and their
  // previews; the 3D view is publication::makeViewer's (PublicationFiles).
  QStringList designs() const;
  QStringList pictures() const;
  void suggest(QLineEdit* field, QStringListModel* model, QCompleter* completer);
  // Suggest with AI pressed: the chat asked (mitcad#2609).
  void suggestWithAi();
  // The note under Publish…'s form after a fill, gone once a field is
  // edited.
  void showSuggestNote(bool on);

  Host m_host;
  QString m_projectId;
  QString m_root;
  QString m_loggedCard;
  int m_generation = 0;

  QLabel* m_name = nullptr;
  QLabel* m_licence = nullptr;
  QLabel* m_visibility = nullptr;
  QWidget* m_chips = nullptr;
  // The tags' and the description's rows, hidden while Publish… is open.
  QWidget* m_tagsLine = nullptr;
  QWidget* m_descriptionLine = nullptr;
  QHBoxLayout* m_chipRow = nullptr;
  QToolButton* m_tagsEdit = nullptr;
  QLineEdit* m_tagsField = nullptr;
  QStringListModel* m_tagsModel = nullptr;
  QCompleter* m_tagsCompleter = nullptr;
  QLabel* m_descriptionText = nullptr;
  QToolButton* m_descriptionEdit = nullptr;
  QWidget* m_descriptionBox = nullptr;
  QPlainTextEdit* m_descriptionField = nullptr;
  QLabel* m_descriptionProblem = nullptr;
  QPushButton* m_descriptionSave = nullptr;
  QPushButton* m_descriptionCancel = nullptr;
  QLabel* m_published = nullptr;
  QPushButton* m_viewPublished = nullptr;
  QPushButton* m_publish = nullptr;
  QString m_publishedUrl;
  bool m_isPublished = false;
  // The designs as the project's public page lists them (mitcad#2387).
  QVector<spaces::Design> m_designs;

  // Publish…'s fields, in the card.
  QWidget* m_publishBox = nullptr;
  QLineEdit* m_title = nullptr;
  QPlainTextEdit* m_description = nullptr;
  QLineEdit* m_pubTags = nullptr;
  QStringListModel* m_pubTagsModel = nullptr;
  QCompleter* m_pubTagsCompleter = nullptr;
  QComboBox* m_category = nullptr;
  QLabel* m_pictures = nullptr;
  QLabel* m_viewerLine = nullptr;
  // The parts that keep their own licence (mitcad#6093), hidden for none.
  QLabel* m_partsNote = nullptr;
  QLabel* m_status = nullptr;
  QLabel* m_problem = nullptr;
  QPushButton* m_send = nullptr;
  QPushButton* m_cancel = nullptr;
  // Suggest with AI beside Description and its note (mitcad#2609);
  // m_filling while a suggestion fills the fields.
  QPushButton* m_suggest = nullptr;
  QLabel* m_suggestNote = nullptr;
  bool m_filling = false;
  bool m_busy = false;
};

} // namespace mitcad
