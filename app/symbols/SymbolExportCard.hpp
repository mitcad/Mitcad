// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonObject>
#include <QPointF>
#include <QString>

#include <optional>

#include "SymbolCard.hpp"
#include "SymbolList.hpp"

class QComboBox;
class QLabel;
class QLineEdit;

namespace mitcad::symbols {

class SymbolPictureView;

// Export as Symbol (mitcad#6225, app/COMMANDS.md "The Symbol Library"): the
// selection drawn with its base point, how many objects are selected and,
// on a line of its own, how many of them cannot be in a symbol and are left
// out (mitcad#6444; hidden when none is), the symbol's Name, Group and Search
// Words, Base Point (the point clicked in the view, the selection's middle
// until then), Size and Save To. A name the library has brings that symbol's
// group, search words and size into the fields not changed by the user, so
// that replacing it does not lose them. OK saves it (it asks before a symbol
// of that name is replaced); what was drawn stays.
//
// Logged for UI tests: `Export as Symbol card shown: 3 objects, base point
// at 20,15`, `Export as Symbol base point: 10,10`, `Export as Symbol saved:
// Angle in my`, `Export as Symbol card closed`.
class SymbolExportCard : public SymbolCard {
  Q_OBJECT

public:
  // Runs `symbol.add` with the card's fields; the reason in words when it
  // was refused, empty when it was saved.
  using Add = std::function<QString(const QJsonObject& command)>;

  SymbolExportCard(SymbolQuery query, Add add, QWidget* window, std::function<QRect()> area);

  // Opens the card on a selection: `selection` its fields for the query
  // `symbol_selection` and for `symbol.add` (`sketch` and `items`, or
  // `drawing`, `sheet` and `handles`), `count` how many objects.
  // The reason in words when the selection cannot be a symbol.
  QString start(const QJsonObject& selection, int count);
  // A point clicked in the view: the base point.
  void setBase(QPointF at);
  // OK, from the view: Enter there while the base point is asked.
  void accept();
  // Where the base point is now, in the selection's coordinates.
  std::optional<QPointF> base() const { return m_base; }

protected:
  void opened() override;
  void entered() override;

private:
  QString look();
  void fillGroups();
  // The library's symbol of the name typed, in any case; empty when it has
  // none.
  QJsonObject sameName() const;
  // Group, Search Words and Size of the symbol of the name typed, or the
  // empty card's, in each field that still has what was filled in last.
  void fillFromName();
  void save();
  void refuse(const QString& why);
  QString library() const;

  SymbolQuery m_query;
  Add m_add;
  QJsonObject m_selection;
  int m_count = 0;
  std::optional<QPointF> m_base;
  bool m_clicked = false;
  // What fillFromName() filled in last.
  QString m_filledGroup;
  QString m_filledWords;
  int m_filledSize = 0;
  SymbolPictureView* m_picture = nullptr;
  QLabel* m_what = nullptr;
  QLabel* m_leftOut = nullptr;
  QLineEdit* m_name = nullptr;
  QComboBox* m_group = nullptr;
  QLineEdit* m_words = nullptr;
  QLabel* m_baseText = nullptr;
  QComboBox* m_size = nullptr;
  QComboBox* m_library = nullptr;
  QLabel* m_refusal = nullptr;
};

} // namespace mitcad::symbols
