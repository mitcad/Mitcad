#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A library sent from the command line with its components' 3D views and size
tables (mitcad#8141): `library_submit` with "make_views": true against the
stand-in service (`mitcad-cli cloud test-server`).

The spacer has a closed table of two sizes, Short (10 mm) and the default Long
(30 mm); its file is saved in the size Short, with a second body hidden. The
block has one size, the bare design no body. Checked: the view that the
stand-in gives back of the spacer is the default size and holds only the body
shown; the block has a view and no table; the bare design neither, with the
reason in the answer; sent again as version 1.0.1, nothing is uploaded again.

  python3 library-views-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import base64
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

import test_time_scale

REDIRECT = "http://127.0.0.1:1/callback"


def box(x, height):
    return {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0], "length": 20, "width": 20,
                                          "height": height, "operation": "new_body"}}


DESIGNS = {
    "spacer": [
        {"cmd": "add_parameter", "name": "Size", "expression": "'S'"},
        {"cmd": "add_parameter", "name": "H", "expression": "10 mm"},
        box(0, "H"), box(100, 5),
        {"cmd": "set_body_visible", "uid": "F2.b0", "visible": False},
        {"cmd": "set_configurations", "configurations": {
            "options": ["Size"], "closed": True, "parameters": ["H"], "default": "Long",
            "rows": [{"name": "Short", "values": {"Size": "'S'", "H": "10 mm"}},
                     {"name": "Long", "values": {"Size": "'L'", "H": "30 mm"}}]}},
        {"cmd": "apply_configuration", "name": "Short"}],
    "block": [box(0, 5)],
    "bare": [{"cmd": "add_parameter", "name": "H", "expression": "10 mm"}],
}


def check(name, condition, told):
    if not condition:
        sys.exit(f"FAIL: {name}: {told}")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_args):
        return None


class Test:
    def __init__(self, cli, work):
        self.cli, self.work, self.service = cli, work, ""

    def call(self, arguments, what):
        done = subprocess.run([self.cli] + arguments, cwd=self.work, capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=test_time_scale.limit(60), check=False)
        check(what, done.returncode == 0, f"exit status {done.returncode}\n{done.stdout}{done.stderr}")
        return done.stdout

    def http(self, path, body=None, token=None):
        request = urllib.request.Request(self.service + path, data=body)
        if token:
            request.add_header("Authorization", f"Bearer {token}")
        with urllib.request.urlopen(request, timeout=test_time_scale.limit(20)) as answer:
            return answer.read()

    def sign_in(self):
        """The tokens of a new sign-in, which the stand-in approves at once."""
        verifier = "library-views-test-" + "v" * 40
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()
        query = urllib.parse.urlencode({
            "response_type": "code", "client_id": "mitcad-app", "redirect_uri": REDIRECT, "state": "s",
            "code_challenge": challenge, "code_challenge_method": "S256"})
        try:
            urllib.request.build_opener(NoRedirect).open(f"{self.service}/api/v1/oauth/authorize?{query}",
                                                        timeout=test_time_scale.limit(20))
            sys.exit("FAIL: the sign-in did not redirect")
        except urllib.error.HTTPError as redirect:
            back = urllib.parse.urlparse(redirect.headers["Location"])
        code = urllib.parse.parse_qs(back.query)["code"][0]
        form = urllib.parse.urlencode({"grant_type": "authorization_code", "code": code, "code_verifier": verifier,
                                       "client_id": "mitcad-app", "redirect_uri": REDIRECT})
        return json.loads(self.http("/api/v1/oauth/token", form.encode()))

    def send(self):
        """`library_submit`'s answer, and the version approved."""
        commands = [
            {"cmd": "resume", "service": self.service, "refresh_token": self.sign_in()["refresh_token"]},
            {"cmd": "library_submit", "service": self.service, "dir": os.path.join(self.work, "library"),
             "stage": os.path.join(self.work, "stage"), "notes": "Spacers.", "make_views": True}]
        answers = self.call(["cloud", "command", json.dumps(commands)], "library_submit").splitlines()
        self.http("/fake/library-review", json.dumps({"library": "test-views", "decision": "approve"}).encode())
        return json.loads(answers[-1])

    def page(self, component):
        return json.loads(self.http(f"/api/v1/libraries/test-views/components/{component}",
                                    token=self.sign_in()["access_token"]))


def shown(view):
    """The size (mm, sorted) of each mesh of a binary glTF file."""
    check("the view", view[:4] == b"glTF", view[:20])
    length = struct.unpack("<I", view[12:16])[0]
    gltf = json.loads(view[20:20 + length])
    sizes = []
    for mesh in gltf["meshes"]:
        bounds = [gltf["accessors"][p["attributes"]["POSITION"]] for p in mesh["primitives"]]
        sizes.append(sorted(round(1000 * (max(b["max"][axis] for b in bounds) - min(b["min"][axis] for b in bounds)), 2)
                            for axis in range(3)))
    return sizes


def views_and_tables(test):
    sent = test.send()
    check("the views sent", (sent["views"]["sent"], sent["views"]["uploaded"]) == (2, 2), sent)
    check("the component without a view", [(w["component"], bool(w["reason"])) for w in sent["views"]["without"]]
          == [("bare", True)], sent)
    check("the tables sent", sent["tables"] == {"sent": 1, "without": []}, sent)
    page = test.page("spacer")
    check("the spacer's table", page["configuration"] == {
        "options": ["Size"], "columns": ["H"], "default": "Long",
        "rows": [{"name": "Short", "values": {"Size": "S", "H": "10 mm"}},
                 {"name": "Long", "values": {"Size": "L", "H": "30 mm"}}]}, page)
    view = test.http("/api/v1/libraries/test-views/components/spacer/viewer", token=test.sign_in()["access_token"])
    check("the spacer's view: the default size, the hidden body left out", shown(view) == [[20, 20, 30]], shown(view))
    block, bare = test.page("block"), test.page("bare")
    check("the block", block.get("viewer_url") and not block.get("configuration"), block)
    check("the bare design", not bare.get("viewer_url") and not bare.get("configuration"), bare)
    print("ok   the default size's view and the table of the spacer; the block's view; the bare design without either")


def sent_again(test):
    path = os.path.join(test.work, "library", "mitcad-library.json")
    with open(path, encoding="utf-8") as f:
        manifest = json.load(f)
    manifest["library_version"] = "1.0.1"
    with open(path, "w", encoding="utf-8") as f:
        json.dump(manifest, f)
    sent = test.send()
    check("sent again", (sent["views"]["sent"], sent["views"]["uploaded"]) == (2, 0), sent)
    print("ok   sent again unchanged: both views kept, none uploaded")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    os.environ["MITCAD_LIBRARIES_DIR"] = os.path.join(work, "cache")
    test = Test(os.path.abspath(args.cli), work)
    test.call(["library", "init", "library", "--id", "test-views", "--name", "Spacers", "--license", "CC0-1.0",
               "--author", "Views Tester"], "library init")
    for name, commands in DESIGNS.items():
        with open(os.path.join(work, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(commands, f)
        test.call(["run", f"{name}.json", "--save", f"{name}.mitcad"], name)
        test.call(["library", "add", "library", f"{name}.mitcad", "--id", name, "--name", name.capitalize(),
                   "--category", "spacers"], f"library add {name}")
    path = os.path.join(work, "library", "mitcad-library.json")
    with open(path, encoding="utf-8") as f:
        manifest = json.load(f)
    manifest["library_version"] = "1.0.0"
    with open(path, "w", encoding="utf-8") as f:
        json.dump(manifest, f)

    address = os.path.join(work, "address")
    with open(os.path.join(work, "server.log"), "wb") as log, subprocess.Popen(
            [test.cli, "cloud", "test-server", "--address-file", address, "--scenario", "libraries"],
            stdout=log, stderr=subprocess.STDOUT) as server:
        try:
            end = time.monotonic() + test_time_scale.limit(20)
            while not (os.path.exists(address) and os.path.getsize(address)):
                check("the stand-in service", time.monotonic() < end and server.poll() is None, "it did not start")
                time.sleep(0.05)
            with open(address, encoding="utf-8") as f:
                test.service = f.read().strip()
            views_and_tables(test)
            sent_again(test)
        finally:
            server.kill()
    print("library views: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
