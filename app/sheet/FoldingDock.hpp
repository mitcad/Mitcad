// SPDX-License-Identifier: MIT
#pragma once

// The Folding panel (mitcad#6759, app/command-notes/folding.md): a dock under
// the 3D view, like CNC's Simulate player (cam/CamPlayerDock.hpp). One row
// with the transport (flat pattern, previous fold, play, next fold,
// finished part), the slider from the flat pattern (0 %) to the finished
// part (100 %), the percentage and Fold all at once; under it the fold
// under way with its angle, Find Collision with what it found, and once, in
// words, what the stages do not show. The main window draws the sheet at
// the place it says (placeChanged).
//
// Keys while it has the focus: Space plays or pauses, Left and Right step a
// fold, Home and End go to the flat pattern and the finished part, Escape
// closes it.

#include <QDockWidget>
#include <QElapsedTimer>
#include <QHash>
#include <QString>
#include <QTimer>

#include "FoldingStage.hpp"

class QCheckBox;
class QLabel;
class QPushButton;
class QSlider;
class QToolButton;

namespace mitcad {

class FoldingDock : public QDockWidget {
  Q_OBJECT

public:
  explicit FoldingDock(QWidget* parent = nullptr);

  // The sheet it is for, by its name; at the finished part, stopped, with
  // nothing found.
  void setSheet(const QString& name);
  // The stage as it is drawn: the fold under way, the steps' places and
  // what is not shown. The slider and the percentage stay.
  void setState(const sheet::FoldingState& state);
  // What Find Collision found; `known` false: not looked for.
  void setCollision(const sheet::FoldingCollision& found, bool known);

  double percent() const { return m_percent; }
  bool together() const;
  // Goes to a percentage of the way (placeChanged).
  void setPercent(double percent);
  void stop();
  bool playing() const { return m_timer.isActive(); }

signals:
  void placeChanged(double percent);
  // Fold all at once was turned on or off: other stages at the same place.
  void togetherChanged(bool together);
  void collisionAsked();
  // Closed by its button or Escape.
  void closed();

protected:
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void closeEvent(QCloseEvent* event) override;
  void hideEvent(QHideEvent* event) override;
  void showEvent(QShowEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  QToolButton* transport(const char* name, const QString& icon, const QString& label, const QString& tip);
  void togglePlay();
  void step();
  void showPercent();
  // For UI tests: where the slider's handle and a few places on it are.
  void logPlaces();

  double m_percent = 100.0;
  sheet::FoldingState m_state;
  QSlider* m_slider = nullptr;
  QToolButton* m_play = nullptr;
  QLabel* m_percentLabel = nullptr;
  QCheckBox* m_together = nullptr;
  QLabel* m_fold = nullptr;
  QPushButton* m_find = nullptr;
  QLabel* m_found = nullptr;
  QLabel* m_notes = nullptr;
  QHash<int, QToolButton*> m_keyButtons; // the slider's keys
  QTimer m_timer;
  QTimer m_places; // the places logged once the layout has settled
  QElapsedTimer m_clock;
  QString m_loggedPlaces;
};

} // namespace mitcad
