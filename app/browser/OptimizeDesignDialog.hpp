// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

class QCheckBox;
class QLabel;
class QPushButton;
class QShowEvent;

namespace mitcad {

// Optimize Design… (mitcad#5143, Manage › Design and the File menu): what
// the design keeps that nothing in it uses, from the model's
// `unused_resources` query, by kind: a section per kind with its total, and
// per item a check box with its name as the design shows it and its size
// in kB or MB. The line beside the buttons says what the checked items
// free ("Frees 24.3 MB"); Remove (the primary button) closes the window
// with the checked items (chosenItems()), which the caller removes with one
// `remove_unused_resources` command, the undo step Optimize Design;
// Cancel changes nothing. With nothing unused the window says so and has
// only Close. No ids, digests or kind keys are shown.
//
// Checked at the start (the owner, 15.12.2026): every kind but the user
// parameters and the tables. An item that is unused only once others go
// (`freed_by`: an appearance only an unused material lists) can be checked
// only while those are checked; unchecking one of them unchecks it.
//
// Logs `Optimize Design opened: <n> unused items in <k> kinds, <size>` (or
// `Optimize Design opened: nothing unused`), each item as `Optimize Design
// item <kind>/<name>: <size>, checked|unchecked[, freed by <names>]`, the
// checks' changes as `Optimize Design <name>: checked|unchecked`, the line
// as `Optimize Design frees: <text>`, and the places as `Optimize Design
// item <name> at x,y`, `Optimize Design remove at x,y` and `Optimize Design
// cancel at x,y` (`close` in the plain state).
class OptimizeDesignDialog : public QDialog {
  Q_OBJECT

public:
  using Query = std::function<QJsonObject(const QJsonObject&)>;
  explicit OptimizeDesignDialog(Query query, QWidget* parent = nullptr);

  // The checked items as `remove_unused_resources` takes them
  // (`[{"kind", "id"}]`).
  QJsonArray chosenItems() const;
  // The checked items' total in words ("24.3 MB").
  QString chosenSize() const;
  // Whether the design keeps anything unused.
  bool anythingUnused() const { return !m_items.isEmpty(); }

  // A size as the window shows it: kB or MB, one decimal ("1.2 kB").
  static QString sizeText(qint64 bytes);
  // A kind's heading in the window, plural ("Materials"); empty for a kind
  // this version does not know.
  static QString kindHeading(const QString& kind);
  // Whether a kind's items start checked (every kind but the user
  // parameters and the tables).
  static bool checkedAtStart(const QString& kind);

protected:
  void showEvent(QShowEvent* event) override;

private:
  struct Item {
    QString kind;
    QString id;
    QString name;
    QString heading;
    qint64 bytes = 0;
    // The items (indices) whose removal frees it.
    QVector<int> freedBy;
    QCheckBox* check = nullptr;
  };

  void checkChanged(int index);
  // Keeps the items freed by others checkable only while those are
  // checked.
  void followFreeing();
  void updateTotal();
  void scheduleLogPlaces();
  void logPlaces();

  QVector<Item> m_items;
  QLabel* m_total = nullptr;
  QPushButton* m_remove = nullptr;
  QPushButton* m_cancel = nullptr;
  QString m_loggedPlaces;
  bool m_following = false;
};

} // namespace mitcad
