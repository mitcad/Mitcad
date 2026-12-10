// SPDX-License-Identifier: MIT
#pragma once

// Insert from Community (mitcad#2360) in a window of its own (mitcad#4070,
// once the MitCad Cloud tab of the library window): the Community's
// published parts (CommunityPicker) with one primary button that follows
// the selected card, Insert or Sign In… (off when the license allows no
// changed copies). A double click on a card does what the button does.
// Insert closes the window with the choice; the main window fetches the
// part and inserts it (MainWindow::insertCommunityPart).
//
// Logs for the UI tests: "Insert from Community button: Insert" ("Sign
// In", " (off)" while it is off) when that changes, and "Insert from
// Community: insert <publication> (<licence>)" when chosen.

#include <optional>

#include <QDialog>
#include <QString>

#include "CommunityData.hpp"

class QPushButton;

namespace mitcad {

class CloudCommunity;
class CommunityPicker;

class CommunityInsertDialog : public QDialog {
  Q_OBJECT

public:
  // The part chosen: the publication, the gallery's licences, the fork's
  // licence and the design in it ("" the first).
  struct Choice {
    community::Publication publication;
    community::Meta meta;
    QString licence;
    QString design;
  };

  // `cloud`: the window's community of MitCad Cloud, on.
  explicit CommunityInsertDialog(CloudCommunity* cloud, QWidget* parent = nullptr);
  std::optional<Choice> choice() const { return m_choice; }

private:
  void setPrimary();
  void primary();

  CommunityPicker* m_picker = nullptr;
  QPushButton* m_primary = nullptr;
  QString m_logged;
  std::optional<Choice> m_choice;
};

} // namespace mitcad
