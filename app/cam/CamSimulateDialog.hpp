// SPDX-License-Identifier: MIT
#pragma once

// Simulate of the CNC group (mitcad#1013, app/COMMANDS.md "The CNC
// group"): a small window beside the 3D view that plays a setup's
// toolpaths back. Its slider runs over the tool's places along the moves
// (cam::PlaybackPoint), Play moves it on by itself; the main window draws
// the tool at the place and highlights its operation, and the stock as
// cut there; at the end the material left in words with the legend of the
// stock's shades.
//
// Moves, readouts and graphics (mitcad#3629): Next Move takes the slider to
// the end of the move (the end of the move it is part way along, else of
// the next one), Playback speed sets Play's pace (0.1× to 10×), the
// readouts under the slider say the work offset, the tool tip in the
// program's coordinates, the spindle speed and the feed at the place and
// the setup's estimated run time, and the check boxes show or hide the
// tool, its holder and the spindle, the machine's zones and the stock.

#include <utility>
#include <vector>

#include <QColor>
#include <QDialog>
#include <QList>
#include <QString>
#include <QTimer>

class QCheckBox;
class QComboBox;
class QLabel;
class QPushButton;
class QSlider;

namespace mitcad {

class CamSimulateDialog : public QDialog {
  Q_OBJECT

public:
  explicit CamSimulateDialog(QWidget* parent = nullptr);

  // A playback of `points` places, the slider at the first; `moveEnds`
  // the places where a move ends (cam::moveEnds), Next Move's stops.
  void setPlayback(int points, const std::vector<int>& moveEnds = {});
  int position() const;
  // What the place is, in words, under the slider ("Contour 1, move 12
  // of 40").
  void setPositionText(const QString& text);
  // The readouts at the place (mitcad#3629): the work offset ("G54"), the
  // tool tip, the spindle speed and the feed, each a whole text.
  void setReadouts(const QString& workOffset, const QString& tip, const QString& spindle, const QString& feed);
  // The setup's estimated run time in words.
  void setRunTime(const QString& text);
  // The material left at the end in words under the slider, with the
  // legend of the stock's shades (`colors`: the stock, thin, thick and cut
  // into the part, the view's); an empty text hides both.
  void setRemaining(const QString& text, const QList<QColor>& colors);
  // Which graphics the setup has to show (mitcad#3629): the holder and
  // spindle, the machine's zones; the tool and the stock always.
  void setGraphics(bool holder, bool zones);
  bool showsTool() const;
  bool showsHolder() const;
  bool showsZones() const;
  bool showsStock() const;
  // Color by feed (mitcad#8014), off at first, and its scale: each color
  // with its feed in the program's units; none hides it.
  bool colorsByFeed() const;
  void setFeedScale(const QList<std::pair<QColor, QString>>& scale);
  // Play's pace, times the normal one.
  double playbackRate() const;
  // Next Move, as its button does.
  void nextMove();

signals:
  void positionChanged(int index);
  // A graphics check box changed.
  void graphicsChanged();

protected:
  void hideEvent(QHideEvent* event) override;

private:
  void togglePlay();
  void pause();
  void step();

  QSlider* m_slider = nullptr;
  QPushButton* m_play = nullptr;
  QPushButton* m_next = nullptr;
  QLabel* m_label = nullptr;
  QLabel* m_workOffset = nullptr;
  QLabel* m_tip = nullptr;
  QLabel* m_spindle = nullptr;
  QLabel* m_feed = nullptr;
  QLabel* m_runTime = nullptr;
  QComboBox* m_rate = nullptr;
  QCheckBox* m_showTool = nullptr;
  QCheckBox* m_showHolder = nullptr;
  QCheckBox* m_showZones = nullptr;
  QCheckBox* m_showStock = nullptr;
  QCheckBox* m_colorByFeed = nullptr;
  QLabel* m_feedScale = nullptr;
  QLabel* m_remaining = nullptr;
  QLabel* m_legend = nullptr;
  QTimer m_timer;
  std::vector<int> m_moveEnds;
  double m_carry = 0.0; // the part of a place Play has not moved on yet
};

} // namespace mitcad
