// SPDX-License-Identifier: MIT
#pragma once

// Insert from Community (mitcad#2360) in the application: the Community's
// published parts in Insert from Community's window (CommunityPicker.hpp
// in CommunityInsertDialog.hpp, mitcad#4070), a
// part fetched into this computer's cache of Community parts by the core's
// `publication_part` (core/model-api/src/reference/documents.md, "MitCad Cloud: the
// community") and inserted into the open design as a linked component
// whose properties keep where it came from, its license and its
// attribution (the set "Community"). Plain Qt Core, for app.unit; the
// calls are CloudCommunity's, the insert the main window's
// (cloud/MainWindowCommunityInsert.cpp).

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "CommunityData.hpp"

namespace mitcad::community {

// A part in the cache, as `publication_part` answers it.
struct Part {
  bool read = false;     // answered without an error
  bool cached = false;   // taken from the cache, nothing fetched
  QString root;          // its folder in the cache
  QStringList designs;   // its designs, absolute, in the publication's order
  QString service;       // the service's address
  QString publicationId; // the publication: its id, short id, page
  QString shortId;
  QString url;
  QString title;
  QString licence;       // SPDX: the original's
  QString author;
  QString projectId;     // the original project (its newer publications)
  QString publishedAt;   // the publication's date and time (UTC)
  QString attributionLine;
  bool draft = false;    // mitcad-cloud#54
};

Part readPart(const QJsonObject& answer);

// The cache of Community parts: MITCAD_COMMUNITY_PARTS_DIR (tests), else
// "community-parts" in the local application data; "" when the system
// gives no place.
QString partsFolder();

// The design of `part` to insert: the one whose path in the publication is
// `chosen` (its "Design" choice), else the first; "" none.
QString partDesign(const Part& part, const QString& chosen);

// The property set the part's origin is kept in.
QString propertySet();

struct PartProperty {
  QString key;
  QString value;
};

// What the inserted component keeps, in order: Title, Author, License,
// Attribution (only when the license asks for it, or the gallery does not
// name the license), Page, Publication, Project, Published (the date),
// State (Published or Draft). Empty values are left out.
QVector<PartProperty> partProperties(const Part& part, const Meta& meta);

// The `set_property` commands of partProperties on `component` (a uid).
QJsonArray propertyCommands(const QString& component, const Part& part, const Meta& meta);

// The undo step: "Insert Planetary gear set from the Community".
QString insertLabel(const Part& part);

// The logs' line of the tab's cards: "Insert from Community cards: 2 of 6
// (p1 Planetary gear set | <project id> Desk organizer (draft))" ("0 of 0").
QString insertCardsLine(const QVector<Card>& cards, qint64 total);

} // namespace mitcad::community
