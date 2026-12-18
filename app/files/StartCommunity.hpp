// SPDX-License-Identifier: MIT
#pragma once

// The Start page's Community view (mitcad#2335, app/COMMANDS.md "The Start
// tab"): the browser's right column while the Community row is chosen,
// which the left column shows only while MitCad Cloud is on (StartPage,
// StartBrowser.hpp). The calls are the window's CloudCommunity's
// (cloud/CloudCommunity.hpp): nothing is fetched before the row is chosen,
// and nothing while the cloud is off.
//
// - The gallery: the title "Community", the categories of the gallery as
//   filter chips (All first) in rows that wrap, the tags chosen as chips
//   after them (each with its ×: a click takes it away), and the current
//   publications as cards in the designs' card style: the thumbnail (kept
//   on this computer, fetched once), the title, the author and the
//   license on the accent's pill, the category, and the tags as small
//   pills: a click on one narrows the gallery to it (mitcad#2386; every
//   tag chosen must match, at most five, with the category and the
//   search). A page at a time, as the
//   service pages them; the next page is read when the column is scrolled
//   near its end. The browser's own search box searches the community
//   while the row is chosen (after a short pause in the typing, so that
//   not every letter is a call).
// - A card opens its details in place: the breadcrumb Community › title,
//   the images, the author and category, the description, the tags (a
//   click on one goes back to the gallery narrowed to it), the
//   license and what it allows, and the buttons: Copy to My Projects
//   (primary; the fork into the account's personal space, after which the
//   new project opens), View on the Web (the publication's page in the
//   browser). With the app's own identity, or no account, the primary
//   button is Sign In… with the line that copying needs an account; when
//   the license allows no copy, Copy is not offered and the line says so.
//   Open (mitcad#2978), for everyone, beside them: the publication fetched
//   into the cache of Community parts (once there, from the cache), with or
//   without an account (mitcad#2983), and its design opened read-only in a
//   tab of its own (Host::openPublication), without a copy in the account's
//   projects; Design chooses which where the publication has several (the
//   first otherwise). Open is the primary button where Copy is not offered
//   to the account (Sign In…, not allowed).
// - A failed call shows a quiet notice in the column with Retry, never a
//   dialog; its words name no id or address (docs/ui-conventions.md,
//   "What a text says").
//
// Logs for UI tests: "Start page community: categories Mechanical |
// Tools", community::cardsLine ("Start page community cards: 2 of 5 (p1
// Planetary gear set | p2 Cable clip)"), "Start page community picture:
// p1", "Start page community chip: Tools" ("All"), "Start page community
// tag: printable" (chosen), "Start page community tag removed: printable",
// "Start page community details: p1 Planetary gear set; license CC BY
// 4.0; copy" ("sign in", "not allowed"), "Start page community notice:
// <text>" ("none"), "Start page community copy: p1" and "Start page
// community copy failed: <text>", "Start page community open: p1" and
// "Start page community open failed: <text>"; the places (addPlaces): "Start page
// community chip Tools at x,y", "Start page community tag chip printable
// at x,y", "Start page community card p1 at x,y", "Start page community
// card p1 tag printable at x,y", "Start page community details tag gears
// at x,y", "Start page community crumb at x,y", "Start page community
// copy at x,y" ("sign in", "web", "retry", "open", "design").

#include <functional>

#include <QList>
#include <QPair>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../cloud/CommunityData.hpp"

class QAbstractButton;
class QButtonGroup;
class QComboBox;
class QGridLayout;
class QHBoxLayout;
class QLabel;
class QLayout;
class QScrollArea;
class QTimer;
class QToolButton;
class QVBoxLayout;

namespace mitcad {

class CapsuleButton;
class CloudCommunity;

class StartCommunity : public QWidget {
  Q_OBJECT

public:
  struct Host {
    // The window's community (null: no cloud).
    std::function<CloudCommunity*()> community;
    // An address in the browser (logged instead in UI tests).
    std::function<void(const QString& url)> openUrl;
    // The places of the controls may have changed (StartPage::logPlaces).
    std::function<void()> placesChanged;
    // Open (mitcad#2978): the design (`design` its path in the
    // publication, "" the first) read-only in a tab of its own, its
    // Copy to My Projects with the copy's `licence`; `done` with "" once
    // open, else the failure in words. Null: no Open.
    std::function<void(const community::Publication& publication, const QString& licence, const QString& design,
                       std::function<void(const QString& error)> done)>
        openPublication;
  };

  // `scroll` is the page's scroll area: scrolled near the column's end it
  // reads the next page.
  StartCommunity(QScrollArea* scroll, Host host, QWidget* parent = nullptr);

  // The row shown (chosen, or the page shown again with it): the gallery
  // read when it was not yet; `logAgain` logs its cards again (a choice).
  void showView(bool logAgain);
  // The browser's search box while the row is chosen; "" all.
  void setSearch(const QString& text);
  // MitCad Cloud turned off: everything read is forgotten, answers still
  // on their way are dropped.
  void reset();
  // Signed in or out: the details' buttons again.
  void accountChanged();
  // The places of its controls in sight, for StartPage's log.
  void addPlaces(QStringList* lines) const;
  // The gallery again, a publication's details left (Browse Community).
  void showGallery();

protected:
  void resizeEvent(QResizeEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  CloudCommunity* cloud() const;
  void loadMeta();
  void rebuildChips();
  void chooseCategory(const QString& category);
  // A tag chosen (a card's or the details'), or taken away (its chip).
  void addTag(const QString& tag);
  void removeTag(const QString& tag);
  // The details' tags as buttons.
  void fillDetailsTags(const QStringList& tags);
  // The first page for the search and the chip, or the next one.
  void load(bool more);
  void addCards(const QVector<community::Card>& cards);
  void clearCards();
  void layoutCards();
  void logCards();
  // The next page when the column's end is near (and there is one).
  void maybeMore();
  void setNotice(const QString& text, std::function<void()> retry);
  void openDetails(const QString& ref);
  void showDetails();
  void fillOffer();
  void primaryClicked();
  // Open (mitcad#2978): the publication read-only in a tab of its own.
  void openClicked();
  void placesChanged();
  void watch(QWidget* widget);

  QScrollArea* m_scroll;
  Host m_host;

  // The gallery.
  QWidget* m_gallery = nullptr;
  QWidget* m_chips = nullptr;
  QLayout* m_chipLayout = nullptr;
  QButtonGroup* m_chipGroup = nullptr;
  QList<QPair<QPointer<QAbstractButton>, QString>> m_chipButtons; // with their categories ("" All)
  QList<QPair<QPointer<QAbstractButton>, QString>> m_tagChips;    // the tags chosen
  QLabel* m_status = nullptr; // reading, none match
  QWidget* m_cardsArea = nullptr;
  QGridLayout* m_cardGrid = nullptr;
  QList<QPointer<QWidget>> m_cardWidgets;
  int m_cardColumns = 0;
  QLabel* m_more = nullptr; // reading more
  // The notice of a failed call, with Retry (in the gallery or the details).
  QWidget* m_notice = nullptr;
  QLabel* m_noticeText = nullptr;
  QAbstractButton* m_retry = nullptr;
  std::function<void()> m_retryRun;

  // The details.
  QWidget* m_details = nullptr;
  QToolButton* m_crumb = nullptr;
  QLabel* m_detailsTitle = nullptr;
  QHBoxLayout* m_pictureRow = nullptr;
  QList<QPointer<QLabel>> m_pictures;
  QLabel* m_byline = nullptr;
  QLabel* m_description = nullptr;
  QWidget* m_tagsRow = nullptr; // "Tags" and a button per tag
  QLayout* m_tagsLayout = nullptr;
  QList<QPair<QPointer<QAbstractButton>, QString>> m_detailsTags;
  QLabel* m_license = nullptr;
  CapsuleButton* m_primary = nullptr;
  CapsuleButton* m_open = nullptr;   // Open read-only (mitcad#2978)
  QComboBox* m_design = nullptr;     // which design opens, where several
  QAbstractButton* m_web = nullptr;
  QLabel* m_offerLine = nullptr;

  QTimer* m_searchTimer = nullptr;
  QString m_pendingText;

  community::Meta m_meta;
  bool m_metaAsked = false;
  // Each reset (MitCad Cloud off, another account): an older meta answer
  // is dropped. Not m_generation: the first search, asked right after the
  // meta, would drop its answer and the chips never came.
  int m_metaGeneration = 0;
  QString m_text;
  QString m_category;
  QStringList m_tags; // chosen, in the order they were
  QVector<community::Card> m_cards;
  qint64 m_total = 0;
  QString m_nextCursor;
  bool m_loaded = false;  // the first page for the search and the chip
  bool m_loading = false;
  // Each new search, chip or reset: answers of an older one are dropped.
  int m_generation = 0;
  bool m_detailsShown = false;
  QString m_detailsRef;
  community::Publication m_publication;
  bool m_publicationRead = false;
  community::ForkOffer m_offer;
  bool m_copying = false;
  bool m_opening = false;
  QString m_loggedCards;
  QString m_loggedDetails;
  QString m_loggedNotice;
};

} // namespace mitcad
