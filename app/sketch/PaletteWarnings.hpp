// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <vector>

#include <QCoreApplication>
#include <QStringList>
#include <QWidget>

class QAbstractButton;
class QLabel;
class QPoint;
class QVBoxLayout;

namespace mitcad::sketch {

// The Sketch Palette's warnings under its status (mitcad#264): one label
// per warning of the sketch's evaluation. A warning the model gives
// entities for (the `sketch` query's `warning_entities`) looks like a link,
// with a pointing hand, and a click on it calls `activated` with its index;
// the others are plain text.
//
// The first `own` warnings are the sketch feature's own (mitcad#3956, the
// query's `feature_warnings`): those the Timeline and the warnings badge
// show. Under them a compact button, Acknowledge Warning, takes them all
// together, as the right-click menu of each of them does; once they are
// acknowledged they read quietly ("Acknowledged warning: …", the secondary
// text, the warning's icon grayed), still with their links, and the button
// and the menu offer Show Warning Again. The query's own warnings after
// them (redundant constraints) stay as they are.
class PaletteWarnings : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::sketch::PaletteWarnings)

public:
  explicit PaletteWarnings(QWidget* parent = nullptr);

  // Shows the warnings, `entities` one list per warning; the first `own`
  // the feature's, `acknowledged` whether they are.
  void setWarnings(const QStringList& warnings, const std::vector<QStringList>& entities, int own = 0,
                   bool acknowledged = false);
  // Called with the index of a clicked warning that has entities.
  std::function<void(int)> activated;
  // Called with true for Acknowledge Warning, false for Show Warning Again
  // (the button or a feature warning's right-click menu).
  std::function<void(bool)> acknowledge;
  // Logs where each linked warning is ("Palette warning 0 at x,y"), and the
  // acknowledgement's button ("Palette paletteAcknowledgeWarning at x,y:
  // Acknowledge Warning") and each of the feature's warnings ("Palette
  // feature warning 0 at x,y: active|acknowledged"), for UI tests.
  void logLayout() const;

private:
  // A feature warning's right-click menu at `global`.
  void showMenu(const QPoint& global);

  QVBoxLayout* m_layout = nullptr;
  std::vector<QLabel*> m_labels;
  std::vector<bool> m_linked;
  QStringList m_shown;
  std::vector<QStringList> m_entities;
  int m_own = 0;
  bool m_acknowledged = false;
  // Under the feature's warnings: Acknowledge Warning, or Show Warning
  // Again once they are acknowledged (mitcad#3956).
  QWidget* m_acknowledgeRow = nullptr;
  QAbstractButton* m_acknowledgeButton = nullptr;
};

} // namespace mitcad::sketch
