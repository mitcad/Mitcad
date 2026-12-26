// SPDX-License-Identifier: MIT
#pragma once

// MitCad Cloud's secrets on their way into the system's keychain
// (QtKeychain): the sign-in's refresh token and the app's own key, one
// entry per address and secret (cloudKeychainEntry, CloudService.hpp).
//
// The keychain answers through the event loop. As MitCad quits that loop
// turns no more, so each secret holds the end (RemoteTask::EndHold) until
// the keychain has answered and what follows it is done:
// RemoteTask::finishOwn turns the loop for it, within its limit
// (mitcad#6839). Unit test: app.left_task_secret.

#include <functional>

#include <QString>

#include "CloudService.hpp"

class QObject;

namespace mitcad {

// The keychain's service that MitCad Cloud's entries are under: the
// release's, or a trial's own (mitcad#5973): each refresh of the sign-in
// replaces its token, and a token used twice ends the whole sign-in, so a
// trial and a release running at once must not share one.
QString cloudKeychainService();

// The keychain's answer: "" when it did as asked, else its error.
using SecretAnswered = std::function<void(const QString& error)>;

// Keeps `text` as `secret` of `service` in the keychain ("" removes it; one
// that is not there is removed). `answered` runs once the keychain has
// answered, also when it refused, which is logged; not when `context` is
// gone by then (null: it runs in any case). On the UI thread.
void keepSecret(const QString& service, CloudSecret secret, const QString& text, QObject* context,
                SecretAnswered answered);

// Tests only: `keeper` takes the entry and its text in the keychain's place
// and calls `answered` as the keychain would (null: the keychain again).
using SecretKeeper = std::function<void(const QString& entry, const QString& text, SecretAnswered answered)>;
void setSecretKeeperForTests(SecretKeeper keeper);

} // namespace mitcad
