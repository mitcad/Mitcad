// SPDX-License-Identifier: MIT
#include "../StoredSettingsMove.hpp"

#include <CoreFoundation/CoreFoundation.h>

namespace mitcad::mac {

namespace {

// Owns a Core Foundation object that a Copy or Create function returned.
template <typename Ref>
class Owned {
public:
  explicit Owned(Ref ref) : m_ref(ref) {}
  ~Owned() {
    if (m_ref != nullptr) CFRelease(m_ref);
  }
  Owned(const Owned&) = delete;
  Owned& operator=(const Owned&) = delete;
  Ref get() const { return m_ref; }
  explicit operator bool() const { return m_ref != nullptr; }

private:
  Ref m_ref;
};

// The keys the system keeps in an application's domain.
bool systemKey(CFStringRef key) {
  return CFStringHasPrefix(key, CFSTR("NS")) || CFStringHasPrefix(key, CFSTR("AK")) ||
         CFStringHasPrefix(key, CFSTR("Apple")) || CFStringHasPrefix(key, CFSTR("com.apple."));
}

// The domain's keys but the system's, where QSettings writes: the current
// user on any host.
CFMutableArrayRef createOwnKeys(CFStringRef domain) {
  const CFMutableArrayRef own = CFArrayCreateMutable(kCFAllocatorDefault, 0, &kCFTypeArrayCallBacks);
  const Owned<CFArrayRef> all(
      CFPreferencesCopyKeyList(domain, kCFPreferencesCurrentUser, kCFPreferencesAnyHost));
  if (!all) return own;
  for (CFIndex index = 0; index < CFArrayGetCount(all.get()); ++index) {
    const auto key = static_cast<CFStringRef>(CFArrayGetValueAtIndex(all.get(), index));
    if (!systemKey(key)) CFArrayAppendValue(own, key);
  }
  return own;
}

} // namespace

StoredSettingsMove moveStoredSettings(const QString& to, const QStringList& earlier) {
  StoredSettingsMove move;
  const Owned<CFStringRef> target(to.toCFString());
  {
    const Owned<CFMutableArrayRef> present(createOwnKeys(target.get()));
    if (CFArrayGetCount(present.get()) > 0) {
      move.result = StoredSettingsMove::Result::Kept;
      return move;
    }
  }
  for (const QString& domain : earlier) {
    const Owned<CFStringRef> source(domain.toCFString());
    const Owned<CFMutableArrayRef> keys(createOwnKeys(source.get()));
    if (CFArrayGetCount(keys.get()) == 0) continue;
    const Owned<CFDictionaryRef> values(CFPreferencesCopyMultiple(
        keys.get(), source.get(), kCFPreferencesCurrentUser, kCFPreferencesAnyHost));
    if (!values || CFDictionaryGetCount(values.get()) == 0) continue;
    move.from = domain;
    move.count = CFDictionaryGetCount(values.get());
    // One write of them all: an interrupted start leaves none or every one.
    CFPreferencesSetMultiple(values.get(), nullptr, target.get(), kCFPreferencesCurrentUser,
                             kCFPreferencesAnyHost);
    const bool stored =
        CFPreferencesSynchronize(target.get(), kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
    move.result = stored ? StoredSettingsMove::Result::Moved : StoredSettingsMove::Result::Failed;
    return move;
  }
  return move;
}

QString storedSettingsMoveText(const StoredSettingsMove& move) {
  switch (move.result) {
  case StoredSettingsMove::Result::Kept: return QStringLiteral("Stored settings: in their own domain");
  case StoredSettingsMove::Result::Nothing: return QStringLiteral("Stored settings: none from an earlier version");
  case StoredSettingsMove::Result::Moved:
    return QStringLiteral("Stored settings: %1 brought over from %2").arg(move.count).arg(move.from);
  case StoredSettingsMove::Result::Failed:
    return QStringLiteral("Stored settings: %1 of %2 could not be stored").arg(move.count).arg(move.from);
  }
  return QString();
}

} // namespace mitcad::mac
