// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QImage>
#include <QList>
#include <QPoint>
#include <QPointer>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "NoteChart.hpp"
#include "NoteFigure.hpp"
#include "NoteTable.hpp"
#include "NoticeLevel.hpp"

class QEnterEvent;
class QEvent;
class QFormLayout;
class QHBoxLayout;
class QMouseEvent;
class QLabel;
class QPushButton;
class QVBoxLayout;

namespace mitcad {

// A note row (mitcad#655, InputDef::Type::Note): a short text, wrapped and
// never clipped, and its buttons under it, in lines that wrap where they do
// not fit in one (mitcad#7196), or as icons or links on its line. 3D
// Print's own settings, Materials summary and import line ("[Import from
// Slicer…] plate.3mf imported", the link beside the button).
class NoteRow : public QWidget {
  Q_OBJECT

public:
  explicit NoteRow(QWidget* parent = nullptr);
  ~NoteRow() override;
  NoteRow(const NoteRow&) = delete;
  NoteRow& operator=(const NoteRow&) = delete;

  // Shows the text and the buttons; false when it shows them already.
  // `oneLine`: the text on one line, elided in the middle (its whole text
  // the tooltip). Links elide at their end: a row is never wider than the
  // panel. `notice` (InputNote::notice, mitcad#1062) under the text's line
  // at `level`: an error or a warning in its highlight box with the level's
  // icon and word, another level plain grey text.
  bool setNote(const QString& text, const QStringList& actions, const QStringList& icons = {},
               bool oneLine = false, const QString& notice = QString(),
               NoticeLevel level = NoticeLevel::Information);
  // The actions that cannot be done now (InputNote::unavailable,
  // mitcad#7196), after setNote: their buttons disabled.
  void setUnavailable(const QList<int>& actions);
  // The row is the field of a label in `form`: while the form wraps long
  // rows, the row asks for its buttons in one line, so that it stands
  // beside its label only while they fit there, and goes under it otherwise;
  // they wrap where the panel is narrower than that (mitcad#7196).
  void setBesideLabelIn(QFormLayout* form);
  // Its buttons in one line; its least width is its widest button.
  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;
  QString text() const { return m_text; }
  // The notice as given to setNote.
  QString notice() const { return m_notice; }
  // Draws `chart` under the text and the notice (InputNote::chart,
  // mitcad#3354); an empty one hides it. False when it shows it already.
  bool setChart(const NoteChart& chart);
  const NoteChart& chart() const { return m_chart; }
  // Draws `figure` under them (InputNote::figure, mitcad#6571); an empty one
  // hides it. False when it shows it already.
  bool setFigure(const NoteFigure& figure);
  const NoteFigure& figure() const { return m_figure; }
  // Shows `table` under the text and the notice, over the chart
  // (InputNote::table, mitcad#6123); an empty one hides it. False when it
  // shows it already.
  bool setTable(const NoteTable& table);
  const NoteTable& table() const { return m_table; }
  // The middle of a line of the table in the row's coordinates, for the
  // places logged; null while the line is not in sight.
  QPoint tableLineCenter(int line) const;
  // Where the numbers of a column of the table stand on its decimal axis
  // (NoteTable::decimalAxis), a point for each line that has one there, in
  // the row's coordinates: the decimal separator, an integer's end.
  std::vector<QPoint> tableDecimalAxis(int column) const;
  // The tooltip of the text and link buttons (InputDef::tooltip of the row,
  // mitcad#2222: the Plates panel's Take Off Plate); an icon button keeps
  // its action as its tooltip. Set before setNote makes the buttons.
  void setActionTooltip(const QString& tooltip) { m_actionTooltip = tooltip; }
  // The text's label (the notice's is apart): what a note kept from agents
  // marks (InputDef::privateFromAgents), so that its buttons stay in their
  // pictures.
  QLabel* textLabel() const { return m_label; }
  QLabel* noticeLabel() const { return m_noticeLabel; }
  // The buttons in order, for the places logged.
  const std::vector<QPushButton*>& buttons() const { return m_buttons; }
  // Whether it says that something is wrong.
  bool saysError() const { return m_noticeLevel == NoticeLevel::Error; }

  // The row goes (its list is built again, mitcad#8087): told as the
  // pointer's leaving of the row and of its table's line.
  void endHover();

signals:
  // A button was clicked: its index.
  void actionClicked(int index);
  // The pointer came over the row (true) or left it (mitcad#1643: the
  // places of what the row is about painted meanwhile).
  void hovered(bool on);
  // The pointer came over a line of the table: its place, -1 when it left
  // the lines (mitcad#6149: what the line is about marked meanwhile).
  void tableLineHovered(int line);

protected:
  void enterEvent(QEnterEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void leaveEvent(QEvent* event) override;

private:
  QLabel* m_label = nullptr;
  std::vector<QPushButton*> m_buttons;
  QPointer<QFormLayout> m_labelForm; // setBesideLabelIn
  // The text buttons' width in one line; 0 without any.
  int buttonLineWidth() const;
  QString m_text;
  QStringList m_actions;
  QStringList m_icons;
  bool m_oneLine = false;
  QString m_actionTooltip;
  QString m_notice;
  NoticeLevel m_noticeLevel = NoticeLevel::Information;
  QLabel* m_noticeLabel = nullptr; // the notice under the text's line
  QWidget* m_chartView = nullptr;  // the chart under the notice (mitcad#3354)
  NoteChart m_chart;
  QWidget* m_figureView = nullptr; // the figure under the chart (mitcad#6571)
  NoteFigure m_figure;
  QWidget* m_tableView = nullptr;  // the table over the chart (mitcad#6123)
  NoteTable m_table;
  QHBoxLayout* m_textRow = nullptr;
  QVBoxLayout* m_links = nullptr;     // link actions, a row each
  QWidget* m_buttonsWidget = nullptr; // the text buttons' lines, hidden without any
  bool m_hovered = false;             // the pointer over the row (hovered)
  void setHovered(bool on);
};

// The chart as a note row draws it, on white in the light colors and `width`
// wide (mitcad#8145: a study's report); the image has `ratio` pixels to each.
QImage noteChartImage(const NoteChart& chart, int width, double ratio);

} // namespace mitcad
