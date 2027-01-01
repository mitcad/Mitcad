// SPDX-License-Identifier: MIT
#pragma once

// Simulate's player for milling setups (app/COMMANDS.md "The CNC group",
// docs/cam.md "Simulation playback"): a dock under the 3D view, like a
// video player. One row with the transport (start, previous and next tool
// change, operation and move, play, end, reverse), the time slider, the
// time and the speed; the readouts under it (work and machine
// coordinates, feed, spindle, tool, operation, what the machine does);
// the material left at the end with the legend of the stock's shades, or
// with Stock Color Comparison (simulation S6) the stock compared with the
// part at every place: Leftover Stock and Tolerance, the legend of the
// classes and the report in words;
// the problems the simulation found (simulation S5) as red marks on the
// slider (hover: what each is), Previous / Next Problem, Stop at Problems
// (play stops at each), a Problems menu (click: go there) and a line in
// words while a problem's moves are on.
// 1x is the machine's time (cam::PlayerTimeline). The main window draws
// the tool and the stock at the time it says (timeChanged).
//
// Keys while it has the focus: Space plays or stops, Left and Right step a
// move, Page Up and Page Down an operation, Home and End go to the start
// and the end, Escape closes it.

#include <QColor>
#include <QDockWidget>
#include <QElapsedTimer>
#include <QHash>
#include <QList>
#include <QString>
#include <QTimer>

#include <array>
#include <utility>

#include "CamPlayback.hpp"

class QAction;
class QCheckBox;
class QComboBox;
class QDoubleSpinBox;
class QLabel;
class QSlider;
class QToolButton;

namespace mitcad::cam {
class CamLengthBox;
}

namespace mitcad {

class CamPlayerDock : public QDockWidget {
  Q_OBJECT

public:
  explicit CamPlayerDock(QWidget* parent = nullptr);

  // A setup's timeline, the time at its start (timeChanged).
  void setTimeline(const cam::PlayerTimeline& timeline, const QString& setup);
  const cam::PlayerTimeline& timeline() const { return m_timeline; }
  double time() const { return m_time; }
  // Goes to `seconds` on the timeline (timeChanged).
  void setTime(double seconds);
  void setReadout(const cam::PlayerReadout& readout);
  // The design's length unit (mitcad#6456): Leftover Stock, Tolerance and
  // the section's distance (mitcad#6621) are shown and typed in it, the
  // lengths themselves stay and no signal is sent. The readouts are in the
  // program's (PlayerReadout::unit).
  void setLengthUnit(const QString& unit);
  const QString& lengthUnit() const { return m_lengthUnit; }
  // The material left at the end in words with the legend of the stock's
  // shades (`colors`: the stock, thin, thick and cut into the part); an
  // empty text hides both.
  void setRemaining(const QString& text, const QList<QColor>& colors);
  // The stock compared with the part (S6) in words with the legend of the
  // classes (colour, words); an empty text hides both.
  void setComparison(const QString& text, const QList<std::pair<QColor, QString>>& legend);
  // The words of the two above again, in another unit (mitcad#6636): the
  // legend stays.
  void setStockWords(const QString& text);
  // Color by Feed's scale (mitcad#8014): each color with its feed in the
  // program's units, the slowest first; none hides it.
  void setFeedScale(const QList<std::pair<QColor, QString>>& scale);
  // Leftover Stock and Tolerance (S6): shown with Comparison on a milling
  // setup that has a part; the leftover as Simulate begins (the
  // operations' Stock to Leave when they agree: `agreed`), the tolerance
  // 0.05 mm, both kept while the dock is open. In mm, whatever unit the
  // fields show.
  void showCompare(bool shown);
  void setLeftover(double leftover, bool agreed);
  double leftover() const;
  double tolerance() const;
  // Stock to Model (S6-3): on, the reading under the mouse on the stock in
  // words beside it (`setStockToModel`); Frame Worst Leftover and Frame
  // Worst Gouge, enabled when there is one.
  bool stockToModel() const;
  void setStockToModel(const QString& text);
  void setWorst(bool left, bool gouge);
  // The section (I8, docs/cam.md "Section view in Simulate"): on or off,
  // its plane's axis (0 X, 1 Y, 2 Z, the setup's work axes), where it is
  // (work coordinates, mm whatever unit the box shows) and whether the
  // other side is kept; a milling setup's (`showSection`), within the
  // stock's box (`setSectionRange`, work coordinates: the plane goes to the
  // middle when the box or the axis changes); the reading at the mouse in
  // words beside it.
  struct Section {
    bool on = false;
    int axis = 1;
    double at = 0.0;
    bool flipped = false;
  };
  Section section() const;
  void showSection(bool shown);
  void setSectionRange(const std::array<double, 3>& low, const std::array<double, 3>& high);
  void setSectionReading(const QString& text);
  // The problems on the timeline (after setTimeline, which clears them);
  // given again in another unit, the time stays (mitcad#6636).
  // `checked`: the simulation looks for them (a milling setup's): with
  // none found, a green line says so (S6-4).
  // `fixtures`: the setup has some, checked too (FX2): the all-clear says so.
  // `changer`: what the all-clear says of a rack changer's own moves
  // (mitcad#6620), that they are clear or why they were not checked.
  void setProblems(const std::vector<cam::PlayerProblem>& problems, bool checked = true, bool fixtures = false,
                   const QString& changer = {});
  const std::vector<cam::PlayerProblem>& problems() const { return m_problems; }
  // Whether play stops at each problem, kept per user (on by default).
  bool stopAtProblems() const;
  void stop();
  bool playing() const { return m_timer.isActive(); }
  // No run: stopped, no timeline, problems, readouts or words of the stock,
  // titled "Simulate" (the window's design replaced, mitcad#4343). The
  // Display choices and the speed stay.
  void clear();
  // Times the machine's: 0.1 to 200; Max (0) plays the whole program in
  // about ten seconds when that is faster than 200x.
  double speed() const;
  // What it draws of the tool (S4a), kept per user: the tool, its holder
  // (a lathe tool's too: off shows the insert alone), see-through, the
  // programmed point.
  struct Display {
    bool tool = true;
    bool holder = true;
    bool seeThrough = false;
    bool point = true;
    bool table = true;
    bool fixtures = true;
    bool fixturesSeeThrough = false;
    bool colorByFeed = false; // the toolpaths (mitcad#8014)
  };
  Display display() const;
  // How fine Simulate's stock is (simulation S4c), kept per user: Coarse
  // (an eighth of the smallest tool, at most 150,000 nodes: as before
  // S4c), Normal (down to 0.05 mm, at most a million nodes), Fine (down to
  // 0.02 mm, at most four million). Read when Simulate begins.
  enum class StockDetail { Coarse, Normal, Fine };
  static StockDetail stockDetail();
  // How the stock is coloured (S6), kept per user: Comparison (the
  // default: the stock compared with the part at every place), Thickness
  // (the material left at the end, as before S6) or Plain.
  enum class StockColour { Comparison, Thickness, Plain };
  static StockColour stockColour();
  // The `cam_playback` query's `resolution` (0: the tools') and
  // `max_nodes` for it.
  static double stockResolution(StockDetail detail);
  static int stockNodes(StockDetail detail);

signals:
  void timeChanged(double seconds);
  // A Display choice changed.
  void displayChanged();
  // Leftover Stock or Tolerance changed (S6).
  void compareChanged();
  // Stock to Model turned on or off; a Frame Worst button (S6-3).
  void stockToModelToggled(bool on);
  void frameWorst(bool gouge);
  // The section turned on or off, or its axis, place or side changed (I8).
  void sectionChanged();
  // Stock Detail changed: it takes effect when Simulate begins again.
  void stockDetailChanged();
  // Closed by its button or Escape.
  void closed();

protected:
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void closeEvent(QCloseEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  void togglePlay();
  // Play's icon and name: Pause's while it plays.
  void showPlaying();
  void step();
  void showTime();
  // The problems' marks, menu and buttons; the problem line at the time.
  void showProblems();
  void showProblemLine();
  // The first problem after the time (forwards) or the last before it.
  const cam::PlayerProblem* nextProblem(double time) const;
  const cam::PlayerProblem* previousProblem(double time) const;
  QToolButton* transport(const char* name, const QString& icon, const QString& text, const QString& tip);

  cam::PlayerTimeline m_timeline;
  std::vector<cam::PlayerProblem> m_problems;
  bool m_problemsChecked = false;
  bool m_fixturesChecked = false;
  QString m_changerSaid;
  double m_time = 0.0;
  QSlider* m_slider = nullptr;
  QToolButton* m_previousProblem = nullptr;
  QToolButton* m_nextProblem = nullptr;
  QToolButton* m_problemsButton = nullptr;
  QCheckBox* m_stopAtProblems = nullptr;
  QLabel* m_problem = nullptr;
  QToolButton* m_play = nullptr;
  QCheckBox* m_reverse = nullptr;
  QComboBox* m_speed = nullptr;
  QAction* m_showTool = nullptr;
  QAction* m_showHolder = nullptr;
  QAction* m_showTable = nullptr;
  QAction* m_showFixtures = nullptr;
  QAction* m_seeThroughFixtures = nullptr;
  QAction* m_seeThrough = nullptr;
  QAction* m_point = nullptr;
  QAction* m_colorByFeed = nullptr;
  QLabel* m_timeLabel = nullptr;
  QLabel* m_work = nullptr;
  QLabel* m_machine = nullptr;
  QLabel* m_feed = nullptr;
  QLabel* m_spindle = nullptr;
  QLabel* m_tool = nullptr;
  QLabel* m_operation = nullptr;
  QLabel* m_action = nullptr;
  QWidget* m_compare = nullptr;
  cam::CamLengthBox* m_leftover = nullptr;
  cam::CamLengthBox* m_tolerance = nullptr;
  QAction* m_stockNormal = nullptr; // Stock Detail's, their tips a length
  QAction* m_stockFine = nullptr;
  QString m_lengthUnit = QStringLiteral("mm");
  QLabel* m_leftoverNote = nullptr;
  QToolButton* m_stockToModel = nullptr;
  QLabel* m_stockToModelValue = nullptr;
  QToolButton* m_frameLeft = nullptr;
  QToolButton* m_frameGouge = nullptr;
  QWidget* m_section = nullptr;
  QToolButton* m_sectionOn = nullptr;
  QComboBox* m_sectionAxis = nullptr;
  cam::CamLengthBox* m_sectionAt = nullptr;
  QSlider* m_sectionSlider = nullptr;
  QToolButton* m_sectionFlip = nullptr;
  QLabel* m_sectionValue = nullptr;
  std::array<double, 3> m_sectionLow{};
  std::array<double, 3> m_sectionHigh{};
  // The plane's place (mm) to the axis's range: the box, the slider.
  void placeSection(double at);
  QLabel* m_remaining = nullptr;
  QLabel* m_legend = nullptr;
  QLabel* m_feedScale = nullptr;
  QHash<int, QToolButton*> m_keyButtons; // the slider's keys
  QTimer m_timer;
  QElapsedTimer m_clock;
};

} // namespace mitcad
