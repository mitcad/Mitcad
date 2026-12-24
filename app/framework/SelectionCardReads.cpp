// SPDX-License-Identifier: MIT
#include "SelectionCardReads.hpp"

namespace mitcad {

CardPickReads cardPickReads(SelectKind kind, bool wholeOpening, const SelectionCardFields& fields) {
  CardPickReads reads;
  switch (kind) {
  case SelectKind::Face: reads.measure = true; break;
  case SelectKind::Edge: reads.measure = !wholeOpening; break;
  case SelectKind::Body:
    reads.measure = fields.area || fields.volume;
    reads.properties = fields.mass || fields.material;
    break;
  case SelectKind::Component: reads.properties = fields.mass || fields.material; break;
  default: break;
  }
  return reads;
}

CardPickReads cardTotalReads(SelectKind kind, bool wholeOpening, int picks, const SelectionCardFields& fields,
                             bool components) {
  CardPickReads reads;
  if (!fields.totals || picks < 2) {
    return reads;
  }
  const bool bodyTotals = fields.area || fields.volume || fields.mass;
  switch (kind) {
  case SelectKind::Edge: reads.measure = !wholeOpening; break;
  case SelectKind::Face: reads.measure = fields.area; break;
  case SelectKind::Body:
    reads.measure = fields.area || fields.volume;
    reads.properties = bodyTotals && (components || fields.mass);
    break;
  case SelectKind::Component: reads.properties = bodyTotals; break;
  default: break;
  }
  return reads;
}

bool SelectionCardReads::answer(const QString& key, const QJsonObject& request, QString& text) {
  const auto found = m_store.constFind(key);
  if (found != m_store.cend()) {
    text = found.value();
    return true;
  }
  text.clear();
  const bool running = m_runningKeys.contains(key) && !runningStale();
  if (!running && !m_wanted.contains(key)) {
    m_wanted.insert(key, request);
    m_wantedKeys << key;
  }
  return false;
}

bool SelectionCardReads::kept(const QString& key, QString& text) const {
  const auto found = m_store.constFind(key);
  if (found == m_store.cend()) {
    return false;
  }
  text = found.value();
  return true;
}

SelectionCardReads::Batch SelectionCardReads::take() {
  if (running() || m_wantedKeys.isEmpty()) {
    return {};
  }
  Batch batch;
  batch.serial = ++m_serial;
  batch.generation = m_generation;
  for (const QString& key : m_wantedKeys) {
    batch.keys << key;
    batch.requests << m_wanted.value(key);
  }
  m_wantedKeys.clear();
  m_wanted.clear();
  m_runningKeys = QSet<QString>(batch.keys.cbegin(), batch.keys.cend());
  m_asked += static_cast<int>(batch.keys.size());
  m_running = batch;
  return batch;
}

bool SelectionCardReads::give(const Batch& batch, int index, const QString& text) {
  if (batch.generation != m_generation || index < 0 || index >= batch.keys.size()) {
    return false;
  }
  const QString& key = batch.keys.at(index);
  m_store.insert(key, text);
  m_runningKeys.remove(key);
  return true;
}

bool SelectionCardReads::finish(const Batch& batch, bool stopped) {
  if (batch.serial == 0 || batch.serial != m_running.serial) {
    return false;
  }
  if (batch.generation == m_generation) {
    // What a stop left unread is asked again.
    for (int i = 0; i < batch.keys.size(); ++i) {
      const QString& key = batch.keys.at(i);
      if (m_store.contains(key)) {
        continue;
      }
      if (stopped) {
        if (!m_wanted.contains(key)) {
          m_wanted.insert(key, batch.requests.at(i));
          m_wantedKeys << key;
        }
      } else {
        m_store.insert(key, QString()); // ended without its answer: failed
      }
    }
  }
  m_running = Batch();
  m_runningKeys.clear();
  return true;
}

void SelectionCardReads::clear() {
  m_store.clear();
  m_wantedKeys.clear();
  m_wanted.clear();
  m_runningKeys.clear();
  ++m_generation;
  m_asked = 0;
}

} // namespace mitcad
