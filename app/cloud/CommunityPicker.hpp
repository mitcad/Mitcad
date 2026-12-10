// SPDX-License-Identifier: MIT
#pragma once

// The MitCad Cloud tab of Browse Components (mitcad#2360, Insert from
// Community): the Community's published parts, found and chosen to insert
// into the open design (CommunityPart.hpp). It is only made while MitCad
// Cloud is on, and nothing is asked of the service until the tab is first
// shown (activate()); its calls are the window's CloudCommunity's, which
// sends nothing while MitCad Cloud is off.
//
// Above the cards: the search field (searched after a short pause in the
// typing), the categories (All categories first) and Show drafts (off:
// only published projects, mitcad-cloud#54). The cards are the results
// with their thumbnails (a draft's is its project's picture, mitcad#3997;
// one that did not come is asked for again a little later, and at the next
// search), a draft marked so, and once a card's details are read what it
// holds when that is not one design ("3 designs", "Component library");
// Show More fetches the next page. A card's details: at the top the title,
// the maker, Draft when it is one and what it holds (one design, its
// designs by name, or a component library), then Design to insert when it
// has several (by their names), then the license with what it allows, the
// attribution the license asks for, the description and tags. What
// the dialog's primary button does follows the license and the account
// (community::forkOffer): Insert (an account; the part is forked into the
// account's own projects and fetched), Sign In… (copying needs an account),
// or nothing (the license allows no changed copies), the reason in the dim
// line under the details. A failure is a quiet line under the cards, in
// words.
//
// Logs (for the UI tests): "Insert from Community: categories Mechanical |
// Household", "Insert from Community cards: 2 of 6 (p1 Planetary gear set |
// <project id> Desk organizer (draft))", "Insert from Community details: p1 Planetary gear
// set; license CC BY 4.0; insert" ("sign in", "not allowed"; ", draft" after
// the license for a draft), "Insert from Community designs: p1 3 designs:
// Gridfinity baseplate | Gridfinity bin | Gridfinity drawer" (", library"
// after the count for a component library; mitcad#3997), "Insert from
// Community drafts: on" ("off"),
// "Insert from Community failed: <the line>".

#include <QHash>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QWidget>

#include "CommunityData.hpp"

class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QPushButton;
class QTimer;

namespace mitcad {

class CloudCommunity;

class CommunityPicker : public QWidget {
  Q_OBJECT

public:
  explicit CommunityPicker(CloudCommunity* cloud, QWidget* parent = nullptr);

  // The tab shown: the first time the categories and the first page are
  // asked for; later the offer is read again (a sign-in in between).
  void activate();

  // What the dialog's primary button does for the selected card.
  enum class Action { None, Insert, SignIn };
  Action action() const { return m_action; }
  // The publication whose details are shown (empty `shortId`: none), the
  // fork's licence and the design chosen (its path in the publication, ""
  // the first).
  const community::Publication& publication() const { return m_publication; }
  const community::Meta& meta() const { return m_meta; }
  QString licence() const { return m_offer.licence; }
  QString design() const;
  // Sign In… pressed: the account's sign-in in the browser.
  void signIn();

signals:
  // The selection, its details or the offer changed.
  void actionChanged();

protected:
  void changeEvent(QEvent* event) override;

private:
  void search(bool more);
  void showPage(const community::Page& page, bool more);
  void select();
  void showDetails();
  void readOffer();
  void setStatus(const QString& text, bool failure);
  // Design to insert and its label: only for a publication with several
  // designs.
  void showDesignChoice(bool shown);
  // A card's thumbnail asked for (mitcad#3997): shown when it comes; one
  // that does not come is asked for again by m_retry, twice at most.
  void askPicture(const community::Card& card);
  // The cards' text again: the title and its note (community::cardNote).
  void showCardNotes();

  QPointer<CloudCommunity> m_cloud;
  QLineEdit* m_search = nullptr;
  QComboBox* m_category = nullptr;
  QCheckBox* m_drafts = nullptr;
  QListWidget* m_cards = nullptr;
  QLabel* m_status = nullptr;
  QPushButton* m_more = nullptr;
  QLabel* m_head = nullptr; // the title, the maker and what it holds
  QLabel* m_details = nullptr;
  QComboBox* m_design = nullptr;
  QWidget* m_designRow = nullptr;
  QLabel* m_line = nullptr;
  QString m_logged; // the details' last log line
  QTimer* m_typing = nullptr;
  QString m_searched; // the text the cards answer (trimmed)
  QTimer* m_retry = nullptr; // the thumbnails that did not come, again
  community::Meta m_meta;
  QVector<community::Card> m_shown;
  // The details read, by the card's key (shortId): the cards' notes.
  QHash<QString, community::Publication> m_read;
  QSet<QString> m_pictured;      // the cards shown with their thumbnail
  QHash<QString, int> m_retries; // the thumbnails asked for again, by card
  qint64 m_total = 0;
  QString m_next;
  community::Publication m_publication;
  community::ForkOffer m_offer;
  Action m_action = Action::None;
  bool m_activated = false;
  int m_searches = 0;   // a newer search drops an older one's answer
  int m_selections = 0; // the same for the details
};

} // namespace mitcad
