// SPDX-License-Identifier: MIT
#pragma once

// Make Hole Operations… (hole recognition HR2): a mill
// setup's holes in groups, as the cam_hole_plan query gives them, each
// with its drill; ticks and tools chosen here, the plan asked again at
// each change. Accepted, plan() is what to add: the tools not in the
// machine, then the operations (one Spot, one Drill a group).

#include <functional>
#include <optional>

#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>

class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QTableWidget;

namespace mitcad {

class CamHolePlanDialog : public QDialog {
  Q_OBJECT

public:
  struct Host {
    // A model query; throws std::exception when refused.
    std::function<QJsonObject(const QJsonObject&)> query;
    // The design's length unit: what the sizes are shown in, and a bare
    // Spot Diameter is typed in (mitcad#6478).
    QString lengthUnit = QStringLiteral("mm");
  };

  // `machineTools`: the setup's machine's tools (cam_machines' tools), to
  // choose from; `min`, `max`: the diameters taken (a Drill panel's
  // Diameter Range), none: every hole.
  CamHolePlanDialog(Host host, int setup, std::optional<double> min, std::optional<double> max,
                    const QJsonArray& machineTools, QWidget* parent = nullptr);

  // The last plan (cam_hole_plan's answer).
  QJsonObject plan() const { return m_plan; }

private:
  void ask();
  void fill();
  // The Spot Diameter typed, in mm, read as the design's fields are; none
  // when it is empty, or no length above zero (`problem` then says so).
  std::optional<double> spotDiameter(QString* problem) const;
  QString cellText(double millimetres) const;
  QString sizeWords(const QJsonObject& row) const;

  Host m_host;
  int m_setup;
  std::optional<double> m_min;
  std::optional<double> m_max;
  QJsonArray m_tools;
  QJsonObject m_plan;
  QSet<int> m_skipped;
  QHash<int, int> m_chosen; // group -> tool number
  int m_spotTool = 0;
  QTableWidget* m_table = nullptr;
  QCheckBox* m_spot = nullptr;
  QCheckBox* m_tap = nullptr;
  QLineEdit* m_tapClearance = nullptr;
  QLineEdit* m_spotDiameter = nullptr;
  QComboBox* m_spotTools = nullptr;
  QLabel* m_summary = nullptr;
  QPushButton* m_ok = nullptr;
  QString m_spotAsked;  // the Spot Diameter's text the plan was asked with
  QString m_problem;    // why there is no plan to make, in words
  bool m_filling = false;
};

} // namespace mitcad
