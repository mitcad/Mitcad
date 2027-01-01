// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>
#include <vector>

#include <QHash>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QWidget>

#include <gp_Trsf.hxx>

#include "../sketch/SketchModel.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "EventFilterGuard.hpp"

namespace mitcad {

class CommandHost;
class OcctViewer;

// The parameters a click in the view puts into a feature panel's value
// field while that field has the keyboard (mitcad#250): the dimensions of
// the sketches the view shows, drawn as sketch mode draws them, their
// names and values in their boxes (only those: mitcad#587 took out the
// labels of every earlier feature's values, which filled a large design's
// view). A left click on a label names its parameter (picked); the view
// gets no click then. Drawn with QPainter in view pixels over the 3D view;
// the mouse goes through to the view except on a label, and there too where
// a handle of the command takes the press (setYieldsTo).
class ParameterPicker : public QWidget {
  Q_OBJECT

public:
  // A sketch the view shows, as the `sketch` query gives it, placed by the
  // occurrence that places it.
  struct Sketch {
    sketch::SketchModel model;
    gp_Trsf placement;
  };
  ParameterPicker(OcctViewer& viewer, const QString& command);
  ~ParameterPicker() override;

  // What it shows; `texts` are the parameters' values in their units, by
  // name ("40 mm"), as the `parameters` query gives them; `sources` the
  // linked parameters driven dimensions of linked projections measure, by
  // the local name as shown beside it (mitcad#5898: "from Tube_Diameter"),
  // after the value.
  void setContent(std::vector<Sketch> sketches, QHash<QString, QString> texts,
                  QHash<QString, QString> sources = {});
  bool isEmpty() const { return m_sketches.empty(); }
  // Where something else over the view takes a press (the view's
  // coordinates): a label there is neither lit nor clicked.
  void setYieldsTo(std::function<bool(const QPointF&)> yieldsTo) { m_yieldsTo = std::move(yieldsTo); }

signals:
  // A label was clicked: its parameter, and what it stands for ("Sketch1
  // k5").
  void picked(const QString& name, const QString& source);

protected:
  void paintEvent(QPaintEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  struct Label {
    QString name;
    QString source;
    QString text;
    // A linked parameter's (mitcad#5898): "from Tube_Diameter", the end of
    // `text`, drawn in the secondary colour.
    QString linked;
    QRectF rect;
    bool driven = false;
    sketch::DimensionShape shape; // a sketch dimension's lines and arrows
  };

  // The labels as the view shows them now, in the order they are drawn.
  std::vector<Label> layout() const;
  // The label a press at the position takes; -1 when none.
  int labelAt(const QPointF& position) const;
  // "Parameter label <source> <name> at x,y": where the labels are for the
  // camera now (logged as it changes, also where nothing is painted, as in
  // a Windows test session); "... drawn at x,y": where a paint put them
  // (mitcad#1179: the drawn labels follow the camera).
  void logPlaces();
  void logDrawn(const std::vector<Label>& labels);

  OcctViewer& m_viewer;
  EventFilterGuard m_viewerFilter{this};
  QString m_command;
  std::vector<Sketch> m_sketches;
  QHash<QString, QString> m_texts;
  QHash<QString, QString> m_sources;
  std::function<bool(const QPointF&)> m_yieldsTo;
  int m_hover = -1;
  bool m_pressed = false; // a press on a label: its release is not the view's
  QString m_logged;
  QString m_loggedDrawn;
};

// Gathers what a picker shows from the model: the dimensions with
// parameters of the sketches the view shows (CommandHost::shownSketches);
// `texts` gets every parameter's value in its unit, `sources` (when given)
// the linked parameter of each driven dimension of a linked projection
// whose source the model names (mitcad#5898).
void gatherParameterLabels(const CommandHost& host, std::vector<ParameterPicker::Sketch>& sketches,
                           QHash<QString, QString>& texts, QHash<QString, QString>* sources = nullptr);

} // namespace mitcad
