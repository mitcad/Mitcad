# SPDX-License-Identifier: MIT
"""model_render's ray-traced picture on the headless MCP server (mitcad#1489).

A design saved in the workspace, then opened by a read-only server and
rendered by the render worker: a PNG of the asked size within the time
limit, with the camera the fast mode gives for the same arguments, and the
same camera passed back as the view. Without the worker, and with a program
that is no worker, the call is refused with its error code and no image.
An assembly with a part 26 000 km from the rest (mitcad#7853): both modes'
front view shows the near parts, and fitted to the far part it is a cube.

Usage: python3 mcp-raytrace-test.py <mitcad-cli> <mitcad-render> <work folder>
           <far.iam of test_exchange --write-iam> <tools/libraries>
"""

import base64
import json
import os
from pathlib import Path
import queue
import struct
import subprocess
import sys
import threading
import time
import zlib

import test_time_scale

CLI = str(Path(sys.argv[1]).resolve())
WORKER = str(Path(sys.argv[2]).resolve())
WORK = Path(sys.argv[3]).resolve()
FAR = Path(sys.argv[4]).resolve()
sys.path.insert(0, str(Path(sys.argv[5]).resolve()))
import library_previews as previews  # noqa: E402

TIMEOUT = test_time_scale.limit(240)
# The render's own time limit, given to it (not times MITCAD_TEST_TIME_SCALE:
# the render must keep to it), and the call's room beyond it (times it).
TIME_LIMIT = 30
CALL_MARGIN = 60
BOX = {"cmd": "add_feature", "def": {
    "type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, 0], "length": 30, "width": 20, "height": 10,
    "operation": "new_body"}}


class Session:
    """One headless server over stdio; the worker as `worker` names it."""

    def __init__(self, worker, read_only=False):
        env = dict(os.environ)
        env["MITCAD_RENDER_WORKER"] = worker
        args = [CLI, "mcp", "--workspace", str(WORK)] + (["--read-only"] if read_only else [])
        self.stderr = open(WORK / "stderr.txt", "ab")
        self.process = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr, env=env)
        self.lines = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()
        self.next_id = 0
        self.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                    "clientInfo": {"name": "raytrace-test", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(b"")

    def send(self, message):
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        line = self.lines.get(timeout=TIMEOUT)
        assert line, "the server ended"
        response = json.loads(line)
        assert response.get("id") == self.next_id, response
        assert "result" in response, response
        return response["result"]

    def call(self, name, arguments):
        return self.request("tools/call", {"name": name, "arguments": arguments})

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def small_png():
    """A 2 x 2 white PNG."""
    chunk = lambda kind, body: (struct.pack(">I", len(body)) + kind + body
                                + struct.pack(">I", zlib.crc32(kind + body)))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 2, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress((b"\0" + b"\xff" * 6) * 2)) + chunk(b"IEND", b""))


def png_size(data):
    assert data[:8] == b"\x89PNG\r\n\x1a\n", data[:8]
    return struct.unpack(">II", data[16:24])


def same_camera(a, b):
    """Equal up to 1e-6 mm (and degrees): taken back, the height of a
    perspective follows from its distance again."""
    if set(a) != set(b) or a["projection"] != b["projection"]:
        return False
    numbers = lambda camera: [camera[key] for key in ("height", "fov") if key in camera] + \
        camera["eye"] + camera["target"] + camera["up"]
    return all(abs(x - y) <= 1e-6 for x, y in zip(numbers(a), numbers(b)))


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def check_far_part():
    """A picture of all bodies shows the near ones, one fitted to the far
    one shows that. On black: a cube's front is as light as the lower end of
    the theme's background. A fit fills 0.85 of the picture: from the front
    the near cubes are 27 x 30 mm, two of them seen, on 0.16 of the pixels
    (one alone: 0.08); the far cube, a hexagon, is on 0.47 of them (without
    one of its three faces: 0.31)."""
    result = subprocess.run([CLI, "import-iam", str(FAR), "--save", str(WORK / "far.mitcad")],
                            capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=TIMEOUT)
    check(result.returncode == 0, result.stdout + result.stderr)
    session = Session(WORKER, read_only=True)
    handle = session.call("document_open", {"path": "far.mitcad"})["structuredContent"]["document"]
    for quality in ("fast", "raytrace"):
        more = {"samples": 4, "time_limit_s": TIME_LIMIT} if quality == "raytrace" else {}
        for what, view, width, height, share in (
                ({}, "front", 0.7, 0.8, 0.14), ({"fit": ["cube:4"]}, "iso", 0.65, 0.7, 0.42)):
            result = session.call("model_render", {"document": handle, "quality": quality, "view": view,
                                                   "projection": "orthographic", "size": [200, 200],
                                                   "background": "black", **what, **more})
            check(not result["isError"], result)
            shown = previews.drawn_extent(base64.b64decode(result["content"][1]["data"]))
            print(f"far part, {quality}, {view} {what}: {shown}")
            check(shown["width_share"] >= width and shown["height_share"] >= height and shown["share"] >= share,
                  f"the {quality} picture does not show the parts it frames: {shown}")
    session.close()


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    for stale in ("raytrace.png", "box.mitcad"):
        if (WORK / stale).exists():
            (WORK / stale).unlink()

    # The design, saved into the workspace.
    writer = Session(WORKER)
    handle = writer.call("document_create", {})["structuredContent"]["document"]
    result = writer.call("model_command", {"document": handle, "command": BOX})
    check(not result["isError"], result)
    result = writer.call("document_save", {"document": handle, "path": "box.mitcad"})
    check(not result["isError"], result)
    # An image reference, which the ray-traced picture leaves out and says so
    # (mitcad#7204); the design in the file has none.
    result = writer.call("model_command", {"document": handle, "command": {
        "cmd": "insert_image_reference", "data": base64.b64encode(small_png()).decode(), "plane": "xy"}})
    check(not result["isError"], result)
    # Written into the workspace too, at the size asked for.
    arguments = {"document": handle, "quality": "raytrace", "size": [80, 60], "samples": 2,
                 "time_limit_s": TIME_LIMIT, "path": "raytrace.png"}
    result = writer.call("model_render", arguments)
    check(not result["isError"], result)
    check(png_size((WORK / "raytrace.png").read_bytes()) == (80, 60), "the written picture's size")
    check(result["structuredContent"]["path"].endswith("raytrace.png"), result["structuredContent"])
    check("image references are not drawn: Image1" in result["structuredContent"]["warnings"],
          result["structuredContent"]["warnings"])
    writer.close()

    # A read-only server renders it.
    reader = Session(WORKER, read_only=True)
    handle = reader.call("document_open", {"path": "box.mitcad"})["structuredContent"]["document"]
    arguments = {"document": handle, "quality": "raytrace", "view": "iso", "size": [96, 64],
                 "samples": 4, "time_limit_s": TIME_LIMIT}
    started = time.monotonic()
    result = reader.call("model_render", arguments)
    took = time.monotonic() - started
    check(not result["isError"], result)
    content = result["content"]
    check([block["type"] for block in content] == ["text", "image"], content)
    check(content[1]["mimeType"] == "image/png", content[1])
    picture = base64.b64decode(content[1]["data"])
    check(png_size(picture) == (96, 64), "the picture's size")
    found = result["structuredContent"]
    check("image_base64" not in found, "the image left the JSON")
    check(found["quality"] == "raytrace" and found["width"] == 96 and found["height"] == 64, found)
    check(found["bytes"] == len(picture), found)
    check(len(found["bodies"]) == 1, found)
    # Within the time limit (and the worker's start).
    # Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): the render's own time limit it was given.
    check(found["timing_ms"]["render"] <= TIME_LIMIT * 1000, found["timing_ms"])
    margin = test_time_scale.limit(CALL_MARGIN)
    check(took < TIME_LIMIT + margin,
          f"the call took {took:.1f} s, over the render's {TIME_LIMIT} s and {margin} s more "
          f"({CALL_MARGIN} s times the time scale {test_time_scale.factor()} of MITCAD_TEST_TIME_SCALE)")
    camera = found["camera"]
    check(set(camera) >= {"eye", "target", "up", "projection", "height"}, camera)
    # The fast mode's camera for the same arguments (mitcad#1486).
    fast = dict(arguments)
    for key in ("quality", "samples", "time_limit_s"):
        fast.pop(key)
    answer = reader.call("model_render", fast)
    check(not answer["isError"], answer)
    check(answer["structuredContent"]["camera"] == camera,
          f"fast {answer['structuredContent']['camera']} != raytrace {camera}")
    check(answer["structuredContent"]["bodies"] == found["bodies"], answer["structuredContent"]["bodies"])
    # The camera passed back as the view gives the same camera.
    again = reader.call("model_render", dict(arguments, view=camera))
    check(not again["isError"], again)
    check(same_camera(again["structuredContent"]["camera"], camera), again["structuredContent"]["camera"])
    # path writes a file: not on a read-only server.
    refused = reader.call("model_render", dict(arguments, path="other.png"))
    check(refused["isError"] and not (WORK / "other.png").exists(), refused)
    reader.close()

    # No worker: refused with its error code, the fast mode suggested.
    for worker, code in ((str(WORK / "no-such-worker"), "render_worker_missing"),
                         (CLI, "render_worker_failed")):
        session = Session(worker, read_only=True)
        handle = session.call("document_open", {"path": "box.mitcad"})["structuredContent"]["document"]
        result = session.call("model_render", {"document": handle, "quality": "raytrace",
                                               "size": [32, 32], "samples": 1})
        check(result["isError"], result)
        check([block["type"] for block in result["content"]] == ["text"], result["content"])
        check(result["structuredContent"]["error_code"] == code, result["structuredContent"])
        check("fast" in result["structuredContent"]["suggestion"], result["structuredContent"])
        session.close()
    check_far_part()
    print("mcp raytrace test passed")


if __name__ == "__main__":
    main()
