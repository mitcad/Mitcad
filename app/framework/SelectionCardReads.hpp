// SPDX-License-Identifier: MIT
#pragma once
// The selection card's model reads off the UI thread (mitcad#4944, MitCad
// Cloud feedback report 1932: picking a large body held the whole window
// for seconds while the card measured its area and volume).
//
// The card (MainWindow::updateIdleCard) asks the model only what a line it
// shows needs (cardPickReads, cardTotalReads): a body with Area and Volume
// both off, and no Mass, Material or totals shown, asks nothing. What it
// asks is not read while the card is built: SelectionCardReads keeps the
// answers (the window's m_idleMeasurements, one text per read, empty when
// the model could not give it), collects the reads still wanted while the
// card is built, and hands them out as one batch, which the window reads
// on the model's worker (DocumentSession::queriesAsync). The card shows at
// once with what it has; each line still waiting keeps its room and the
// busy mark shows. When the batch's answers come, the card is built again.
//
// A new selection or a changed design (clear) drops the kept answers and
// the reads wanted; a batch still running then is of an older generation,
// and its answers are dropped when they come. A batch the window had to
// stop (it gave way to work of the UI thread) keeps the answers it read;
// its other reads are wanted again. Plain Qt Core, read by the unit test
// selection_card_reads.
#include <QHash>
#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include "Selection.hpp"
#include "SelectionCardFields.hpp"

namespace mitcad {

// Which of the model's queries a pick needs for the lines the card shows.
struct CardPickReads {
  bool measure = false;    // the `measure` query: length, area, volume, radius, ring
  bool properties = false; // the `properties` query: mass and material at the placement
  bool operator==(const CardPickReads& other) const {
    return measure == other.measure && properties == other.properties;
  }
};

// A pick's block on the card: a face is measured whatever Area says (its
// Radius, Diameter and ring lines always show; which a face has is known
// only from the answer), an edge for its Length, a single free edge too
// (mitcad#6374; not a whole opening, `wholeOpening`, which the measure
// query does not take), a body for Area or Volume; a body or a
// component asks the properties for Mass or Material. Anything else: none.
CardPickReads cardPickReads(SelectKind kind, bool wholeOpening, const SelectionCardFields& fields);

// A pick's part of the totals of `picks` picks of its scope (two or more
// add up; SelectionTotals): an edge's length, a face's area when Area is
// shown, a body's area or volume when either is shown and its placement's
// properties for a Mass or where a component is picked too (`components`:
// the same placement counts once); a component's properties for any body
// total. Sketch items read their sketch (not a query of this kind).
CardPickReads cardTotalReads(SelectKind kind, bool wholeOpening, int picks, const SelectionCardFields& fields,
                             bool components);

class SelectionCardReads {
public:
  // One batch of reads: the keys of the store and the requests, in the
  // order they were wanted; `serial` tells batches apart, `generation` the
  // selection they were wanted for.
  struct Batch {
    quint64 serial = 0;
    quint64 generation = 0;
    QStringList keys;
    QVector<QJsonObject> requests;
    bool isEmpty() const { return keys.isEmpty(); }
  };

  explicit SelectionCardReads(QHash<QString, QString>& store) : m_store(store) {}

  // The answer kept for `key`: true with `text` (empty when the read
  // failed). Else false: the read is wanted (asked once the card is built,
  // take) or already running.
  bool answer(const QString& key, const QJsonObject& request, QString& text);
  // A text the card derives from answers, kept beside them (a sketch item's
  // block, the faces' distances): `key`'s text when kept.
  bool kept(const QString& key, QString& text) const;
  void keep(const QString& key, const QString& text) { m_store.insert(key, text); }

  // The reads wanted and not running yet, as a batch that is now running;
  // empty when none are wanted or a batch runs already (one at a time:
  // its end asks for the next).
  Batch take();
  // A running batch's answer to its `index`th read (empty: the model
  // refused it): kept when the batch is of the selection as it is now.
  bool give(const Batch& batch, int index, const QString& text);
  // The batch ended, every read answered or `stopped` part way (a read not
  // answered then is wanted again when it is still of this selection).
  // True when it was the batch running.
  bool finish(const Batch& batch, bool stopped);
  // A new selection or a changed design: the answers kept and the reads
  // wanted go; a batch running is left to end, its answers dropped.
  void clear();

  // Reads wanted and not taken.
  bool wanted() const { return !m_wantedKeys.isEmpty(); }
  // A batch runs (also one of an older selection).
  bool running() const { return m_running.serial != 0; }
  // A batch of an older selection runs: the window may ask it to stop.
  bool runningStale() const { return running() && m_running.generation != m_generation; }
  // Something of this selection is still to come.
  bool pending() const { return wanted() || (running() && !runningStale()); }
  // How many reads were taken since the last clear (the log, the tests).
  int asked() const { return m_asked; }
  quint64 generation() const { return m_generation; }

private:
  QHash<QString, QString>& m_store;
  QStringList m_wantedKeys;
  QHash<QString, QJsonObject> m_wanted;
  QSet<QString> m_runningKeys;
  Batch m_running;
  quint64 m_generation = 1;
  quint64 m_serial = 0;
  int m_asked = 0;
};

} // namespace mitcad
