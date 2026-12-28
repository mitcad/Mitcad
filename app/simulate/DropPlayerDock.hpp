// SPDX-License-Identifier: MIT
// The player of a drop study's motion (mitcad#7011,
// app/command-notes/drop.md): a dock under the 3D view, in the place of the
// milling player's, with the moments the solve kept on a slider. One row: to
// the start, Play or Pause and to the end as icons, the slider and the moment
// it stands at. Play goes through the moments once, from the start when it
// stands at the end, and stops there. The main window draws the moment it
// says (momentChanged).
//
// Keys while it has the focus: Space plays or pauses, Left and Right step a
// moment, Home and End go to the first and the last, Escape closes it.
#pragma once

#include <vector>

#include <QDockWidget>
#include <QString>
#include <QTimer>

class QLabel;
class QSlider;
class QToolButton;

namespace mitcad {

class DropPlayerDock : public QDockWidget {
  Q_OBJECT

public:
  explicit DropPlayerDock(QWidget* parent = nullptr);

  // A study's moments (s) and the end of the time solved, and the moment it
  // stands at; no signal is sent. The same moments again keep it playing.
  void setMoments(const QString& study, const std::vector<double>& times, double end, int moment);
  int moment() const;
  bool playing() const { return m_timer.isActive(); }
  void pause();

signals:
  // By the slider, a key or Play: the moment to draw.
  void momentChanged(int moment);
  // Play pressed, or the motion ended or paused.
  void playingChanged(bool playing);
  // Closed by its title's button or Escape.
  void closed();

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void closeEvent(QCloseEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  void play();
  void step();
  void showMoment();
  void showPlaying();

  std::vector<double> m_times;
  double m_end = 0.0;
  QString m_study;
  QSlider* m_slider = nullptr;
  QToolButton* m_play = nullptr;
  QLabel* m_time = nullptr;
  QTimer m_timer;
};

} // namespace mitcad
