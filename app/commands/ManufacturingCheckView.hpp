// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QWidget>

class QComboBox;
class QVBoxLayout;

namespace mitcad {

// Manufacturing Check's list under its inputs (mitcad#7292;
// app/command-notes/manufacturing-check.md): a component by its name, its
// method in a drop-down, its result in words with the colour and the icon
// of its worst finding, and its findings. Findings of one kind are one row
// with their number, which a click opens to the single ones; one alone is
// its own row. The pointer or the keyboard on a row paints its places in the
// view, a click, Space or Enter on a finding zooms to it.
//
// A component is built again only when its answer changed, so that the
// results come one by one without the others moving.
//
// Logged for the UI tests: a component as it changes ("Manufacturing
// component Bracket: Sheet Metal (automatic): 2 problems, 0 warnings") and
// its findings ("Manufacturing findings Bracket/hole_to_bend: problem: 2");
// with the panel's places "Manufacturing method Bracket at x,y",
// "Manufacturing kind Bracket/hole_to_bend at x,y (folded)" and
// "Manufacturing finding Bracket/hole_to_bend/1 at x,y".
class ManufacturingCheckView : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::ManufacturingCheckView)

public:
  struct Actions {
    // A method chosen in a component's drop-down (Automatic too).
    std::function<void(const QString& component, const QString& method)> methodChosen;
    // The places of the row under the pointer or with the keyboard; none
    // once it left.
    std::function<void(const QJsonArray& places)> hovered;
    // A finding clicked.
    std::function<void(const QJsonObject& finding)> clicked;
  };

  explicit ManufacturingCheckView(QWidget* parent = nullptr);
  void setActions(Actions actions) { m_actions = std::move(actions); }
  // What the check knows so far (CommandHost::showManufacturingCheck).
  void setAnswer(const QJsonObject& answer);
  // The same again from its start: a method that was refused goes back.
  void showAgain();
  // The rows' places in the main window's coordinates.
  QStringList places() const;

private:
  struct Row {
    QString place; // the name its place is logged under
    QWidget* widget = nullptr;
    bool kind = false; // a kind's row, which opens
    bool open = false;
  };
  struct Block {
    QString component;
    QJsonObject shown;
    QWidget* box = nullptr;
    QComboBox* method = nullptr;
    std::vector<Row> rows;
  };

  void build(Block& block, const QJsonObject& component);
  void addFinding(Block& block, QVBoxLayout& column, const QString& place, const QJsonObject& finding, int indent);
  void logPlaces();

  Actions m_actions;
  QJsonObject m_answer;
  std::vector<Block> m_blocks; // in the order shown
  QVBoxLayout* m_column = nullptr;
  QSet<QString> m_open; // the kinds opened, "<component>/<kind>/<level>"
  QStringList m_logged; // the places logged last
};

} // namespace mitcad
