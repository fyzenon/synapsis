#!/usr/bin/env python3
"""Fake HID test server for the Linux hidraw test hook (SYNAPSIS_HID_TEST_SOCKET).

Not a user feature. It speaks the test-only socket protocol of platform_linux.rs so the
shipping hidraw code paths (enumeration, caps, 90-byte Razer reports, Kraken V4 64-byte
frames, Logitech HID++ 2.0, RedDragon EVision, output reports) can be exercised in WSL with
no physical USB devices. The real hidraw path is the shipping path; this server only answers
when SYNAPSIS_HID_TEST_SOCKET is set.

Usage: python3 linux-fake-hid.py /tmp/syn-fake-hid.sock
"""
import json
import os
import socket
import struct
import sys
import threading

SOCK = sys.argv[1] if len(sys.argv) > 1 else "/tmp/syn-fake-hid.sock"

# Interfaces served by the fake. Vendor / product IDs and usage pages match the devices
# listed in the request: Kraken V4 wired + wireless, G502 HERO (6 HID paths), RedDragon
# K582RGB V2 and one unrelated device that the app must ignore.
IFACES = [
    # Kraken V4 wired vendor collection
    dict(device_path="/dev/hidraw0", vendor_id=0x1532, product_id=0x056B, version=0x0100,
         usage_page=0xFF14, usage=0x0001, product="Razer Kraken V4", manufacturer="Razer",
         serial="", input_report_len=64, output_report_len=64, feature_report_len=90,
         caps=dict(usage_page=0xFF14, usage=0x0001, input_report_len=64, output_report_len=64, feature_report_len=90, buttons=0)),
    # Kraken V4 wired HID audio/consumer collection
    dict(device_path="/dev/hidraw1", vendor_id=0x1532, product_id=0x056B, version=0x0100,
         usage_page=0x000C, usage=0x0001, product="Razer Kraken V4", manufacturer="Razer",
         serial="", input_report_len=64, output_report_len=0, feature_report_len=0,
         caps=dict(usage_page=0x000C, usage=0x0001, input_report_len=64, output_report_len=0, feature_report_len=0, buttons=0)),
    # Kraken V4 wireless dongle vendor collection
    dict(device_path="/dev/hidraw2", vendor_id=0x1532, product_id=0x056C, version=0x0100,
         usage_page=0xFF14, usage=0x0001, product="Razer Kraken V4", manufacturer="Razer",
         serial="", input_report_len=64, output_report_len=64, feature_report_len=90,
         caps=dict(usage_page=0xFF14, usage=0x0001, input_report_len=64, output_report_len=64, feature_report_len=90, buttons=0)),
    # Logitech G502 HERO: 6 HID paths (mouse, keyboard, consumer, system control, vendor x2)
    dict(device_path="/dev/hidraw3", vendor_id=0x046D, product_id=0xC08B, version=0x0100,
         usage_page=0x0001, usage=0x0002, product="G502 HERO Gaming Mouse", manufacturer="Logitech",
         serial="", input_report_len=16, output_report_len=0, feature_report_len=0,
         caps=dict(usage_page=0x0001, usage=0x0002, input_report_len=16, output_report_len=0, feature_report_len=0, buttons=16)),
    dict(device_path="/dev/hidraw4", vendor_id=0x046D, product_id=0xC08B, version=0x0100,
         usage_page=0x0001, usage=0x0006, product="G502 HERO Gaming Mouse", manufacturer="Logitech",
         serial="", input_report_len=16, output_report_len=0, feature_report_len=0,
         caps=dict(usage_page=0x0001, usage=0x0006, input_report_len=16, output_report_len=0, feature_report_len=0, buttons=0)),
    dict(device_path="/dev/hidraw5", vendor_id=0x046D, product_id=0xC08B, version=0x0100,
         usage_page=0x000C, usage=0x0001, product="G502 HERO Gaming Mouse", manufacturer="Logitech",
         serial="", input_report_len=16, output_report_len=0, feature_report_len=0,
         caps=dict(usage_page=0x000C, usage=0x0001, input_report_len=16, output_report_len=0, feature_report_len=0, buttons=0)),
    dict(device_path="/dev/hidraw6", vendor_id=0x046D, product_id=0xC08B, version=0x0100,
         usage_page=0x0001, usage=0x0080, product="G502 HERO Gaming Mouse", manufacturer="Logitech",
         serial="", input_report_len=16, output_report_len=0, feature_report_len=0,
         caps=dict(usage_page=0x0001, usage=0x0080, input_report_len=16, output_report_len=0, feature_report_len=0, buttons=0)),
    dict(device_path="/dev/hidraw7", vendor_id=0x046D, product_id=0xC08B, version=0x0100,
         usage_page=0xFF00, usage=0x0001, product="G502 HERO Gaming Mouse", manufacturer="Logitech",
         serial="", input_report_len=20, output_report_len=20, feature_report_len=20,
         caps=dict(usage_page=0xFF00, usage=0x0001, input_report_len=20, output_report_len=20, feature_report_len=20, buttons=0)),
    dict(device_path="/dev/hidraw8", vendor_id=0x046D, product_id=0xC08B, version=0x0100,
         usage_page=0xFF43, usage=0x0001, product="G502 HERO Gaming Mouse", manufacturer="Logitech",
         serial="", input_report_len=20, output_report_len=20, feature_report_len=20,
         caps=dict(usage_page=0xFF43, usage=0x0001, input_report_len=20, output_report_len=20, feature_report_len=20, buttons=0)),
    # RedDragon K582RGB V2: keyboard collection + EVision vendor collection
    dict(device_path="/dev/hidraw9", vendor_id=0x320F, product_id=0x5000, version=0x0100,
         usage_page=0x0001, usage=0x0006, product="Redragon K582RGB V2 Gaming Keyboard", manufacturer="Redragon",
         serial="", input_report_len=16, output_report_len=1, feature_report_len=0,
         caps=dict(usage_page=0x0001, usage=0x0006, input_report_len=16, output_report_len=1, feature_report_len=0, buttons=0)),
    dict(device_path="/dev/hidraw10", vendor_id=0x320F, product_id=0x5000, version=0x0100,
         usage_page=0xFF1C, usage=0x0092, product="Redragon K582RGB V2 Gaming Keyboard", manufacturer="Redragon",
         serial="", input_report_len=64, output_report_len=64, feature_report_len=64,
         caps=dict(usage_page=0xFF1C, usage=0x0092, input_report_len=64, output_report_len=64, feature_report_len=64, buttons=0)),
    # Unrelated device: must never be listed or written.
    dict(device_path="/dev/hidraw11", vendor_id=0x1234, product_id=0x5678, version=0x0100,
         usage_page=0x0001, usage=0x0002, product="Unrelated USB device", manufacturer="Other",
         serial="", input_report_len=8, output_report_len=0, feature_report_len=0,
         caps=dict(usage_page=0x0001, usage=0x0002, input_report_len=8, output_report_len=0, feature_report_len=0, buttons=3)),
]
BY_PATH = {i["device_path"]: i for i in IFACES}
STATS = {}
LOG = []
LOCK = threading.Lock()


def log(msg):
    with LOCK:
        LOG.append(msg)
        print(msg, flush=True)


def xfer_list(_payload):
    out = [{k: v for k, v in i.items() if k != "caps"} for i in IFACES]
    return 0, json.dumps(out).encode()


def xfer_caps(path, _payload):
    if path not in BY_PATH:
        return 1, b"unknown interface"
    return 0, json.dumps(BY_PATH[path]["caps"]).encode()


def xfer_name(path, _payload):
    if path not in BY_PATH:
        return 1, b"unknown interface"
    return 0, BY_PATH[path]["product"].encode()


def razer90(path, req):
    """Razer 90-byte feature exchange reply with a valid status and CRC."""
    r = bytearray(90)
    r[0] = 0x00  # STATUS_SUCCESS
    r[1] = req[1]
    r[4] = req[4]
    r[5] = req[5]
    r[6] = req[6]
    r[7] = req[7]
    r[8:88] = req[8:88]
    c = 0
    for b in r[2:88]:
        c ^= b
    r[88] = c
    return bytes(r)


# ---------------------------------------------------------------------------
# Logitech HID++ 2.0 fake (G502 HERO, device index 0xFF, direct USB)
# ---------------------------------------------------------------------------
FEATURES = {
    0x0000: 0,  # root
    0x0001: 1,  # feature set
    0x0003: 2,  # device fw version
    0x0005: 3,  # device name
    0x2201: 4,  # adjustable dpi
    0x8060: 5,  # report rate
    0x8070: 6,  # color led effects
    0x1B04: 7,  # reprog controls
}
HIDPP_STATE = {"dpi": 1600, "rate_ms": 1, "color": [0x00, 0xFF, 0x00], "mode": 0x0001}


def hidpp_feature(feature_index, fn, params):
    """Return 16 reply bytes for one HID++ 2.0 request on the G502 HERO."""
    r = bytearray(16)
    if feature_index == 0:
        if fn == 0:  # getFeature
            fid = (params[0] << 8) | params[1]
            r[0] = FEATURES.get(fid, 0)
        elif fn == 1:  # ping
            r[0] = 4  # HID++ 2.0
            r[2] = params[2]  # echo ping byte
        return bytes(r)
    if feature_index == 1:  # FEATURE_SET
        if fn == 0:  # getCount
            r[0] = len(FEATURES) - 1
        elif fn == 1:  # getFeatureID
            r[0] = params[0]
            ids = [f for f in sorted(FEATURES) if f != 0x0000]
            fid = ids[params[0] - 1] if 1 <= params[0] <= len(ids) else 0
            r[1] = (fid >> 8) & 0xFF
            r[2] = fid & 0xFF
        return bytes(r)
    if feature_index == 2:  # DEVICE_FW_VERSION
        if fn == 0:
            r[0] = 4  # entity count 1..8
        elif fn == 1:
            r[1:4] = b"G50"
            r[4] = 0x12
            r[5] = 0x34
        return bytes(r)
    if feature_index == 3:  # DEVICE_NAME
        name = b"G502 HERO"
        if fn == 0:
            r[0] = len(name)
        elif fn == 1:
            off = params[0]
            chunk = name[off:off + 16]
            r[0:len(chunk)] = chunk
        elif fn == 2:
            r[0] = 3  # mouse
        return bytes(r)
    if feature_index == 4:  # ADJUSTABLE_DPI
        if fn == 0:
            r[1] = 1  # one sensor
        elif fn == 1:  # getSensorDpiList: 100..25600 step 50
            r[0] = 0
            r[1:3] = struct.pack(">H", 100)
            r[3:5] = struct.pack(">H", 0xE000 | 50)
            r[5:7] = struct.pack(">H", 25600)
        elif fn == 2:  # getSensorDpi
            r[0] = 0
            r[1:3] = struct.pack(">H", HIDPP_STATE["dpi"])
            r[3:5] = struct.pack(">H", 1600)
        elif fn == 3:  # setSensorDpi
            dpi = struct.unpack(">H", bytes(params[1:3]))[0]
            if 100 <= dpi <= 25600:
                HIDPP_STATE["dpi"] = dpi
        return bytes(r)
    if feature_index == 5:  # ADJUSTABLE_REPORT_RATE 0x8060
        if fn == 0:
            r[0] = 0x0B  # 1 ms (1000 Hz), 2 ms (500 Hz), 4 ms (250 Hz)
        elif fn == 1:
            r[0] = HIDPP_STATE["rate_ms"]
        elif fn == 2:
            ms = params[0]
            if ms in (1, 2, 4):
                HIDPP_STATE["rate_ms"] = ms
        return bytes(r)
    if feature_index == 6:  # COLOR_LED_EFFECTS 0x8070
        zone = params[0]
        if fn == 0:  # getInfo
            r[0] = 2  # two lighting zones
        elif fn == 1:  # getZoneInfo
            r[1:3] = struct.pack(">H", 1 if zone == 0 else 0x1122)
            r[3] = 3  # effects: static, cycle, breathing
        elif fn == 2:  # getZoneEffectInfo
            effs = [0x0001, 0x0003, 0x000A]
            e = params[1]
            fid = effs[e] if e < len(effs) else 0
            r[2:4] = struct.pack(">H", fid)
        elif fn == 12:  # getZoneColor
            r[0] = zone
            r[1:4] = bytes(HIDPP_STATE["color"])
        elif fn == 14:  # getZoneEffect (RAM)
            r[0] = zone
            r[1] = 0  # effect index 0 = static
            r[2:5] = bytes(HIDPP_STATE["color"])
            r[5:7] = struct.pack(">H", 2000)
            r[8] = 100
        elif fn in (3, 4, 5, 6, 7, 8, 9, 10, 11, 13):
            # Zone effect/colour setters: accept and keep the last written colour.
            if fn == 5 and len(params) >= 5:
                HIDPP_STATE["color"] = [params[2], params[3], params[4]]
            elif fn == 13 and len(params) >= 4:
                HIDPP_STATE["color"] = [params[1], params[2], params[3]]
        return bytes(r)
    if feature_index == 7:  # REPROG_CONTROLS
        if fn == 0:
            r[0] = 11
        return bytes(r)
    r[0] = 0
    return bytes(r)


def logitech(path, req):
    req = bytes(req)
    dev_index, feature_index, ctrl = req[1], req[2], req[3]
    fn = ctrl >> 4
    params = req[4:20]
    reply = bytearray(20)
    reply[0] = 0x11
    reply[1] = dev_index
    reply[2] = feature_index
    reply[3] = ctrl
    if dev_index not in (0xFF, 0x01):
        reply[2] = 0xFF
        reply[6] = 0x08  # invalid device index
        return bytes(reply)
    reply[4:20] = hidpp_feature(feature_index, fn, params)
    return bytes(reply)


# ---------------------------------------------------------------------------
# RedDragon EVision fake (K582RGB V2, usage FF1C/0092, 64-byte reports)
# ---------------------------------------------------------------------------
EVISION = {
    "header": bytearray([6, 3, 2, 0, 0, 0x00, 0x80, 0xFF]),  # mode 6 normally on, bright 3, speed 2, blue-ish
    "colors": bytearray(128 * 3),
    "table": bytearray(128 * 3),
    "caps": bytearray([0x01, 0x00, 0x00, 0x05, 0x02, 0x00, 0x00]),
}


def reddragon(path, req):
    req = bytes(req)
    cmd = req[3]
    length = req[4]
    offset = req[5] | (req[6] << 8)
    data = req[8:8 + min(length, 56)]
    reply = bytearray(64)
    reply[0] = 0x04
    reply[3] = cmd
    reply[5] = req[5]
    reply[6] = req[6]
    reply[7] = 0x00  # status OK
    out = bytearray()
    if cmd == 0x03:  # caps read (requested byte count in req[4], offset 0)
        out = EVISION["caps"][offset:offset + min(length or len(EVISION["caps"]), 56)]
    elif cmd == 0x05:  # memory read: header/table share one address space
        n = min(length, 56)
        if offset < 8:
            chunk = bytes(EVISION["header"][offset:offset + n])
            out = bytearray(chunk)
            if len(out) < n:
                out += bytes(n - len(out))
        else:
            base = offset - 0xC0
            if 0 <= base < len(EVISION["table"]):
                out = EVISION["table"][base:base + n]
                if len(out) < n:
                    out += bytes(n - len(out))
            else:
                out = bytearray(n)
    elif cmd == 0x06:  # header write
        if offset < 8:
            EVISION["header"][offset:offset + len(data)] = data[:8 - offset]
    elif cmd == 0x10:  # per-key colour read
        n = min(length, 56)
        out = EVISION["colors"][offset:offset + n]
    elif cmd == 0x11:  # per-key colour write
        EVISION["colors"][offset:offset + len(data)] = data
    elif cmd in (0x01, 0x02, 0x12, 0x13):  # begin / end / live frame / end live
        pass
    elif cmd == 0x09:  # key table write
        base = offset - 0xC0
        if 0 <= base < len(EVISION["table"]):
            EVISION["table"][base:base + len(data)] = data
    out = bytes(out[:56])
    reply[4] = len(out)
    reply[8:8 + len(out)] = out
    return bytes(reply)


def k64_reply(req, data, status=0x02):
    """Kraken V4 64-byte report-0x02 reply: status 0x02 accepted, seq/flag/command echoed."""
    r = bytearray(64)
    r[0] = 0x02
    r[1] = status
    r[2] = 0x60 | (req[2] & 0x1F)
    r[6] = 4 + max(1, len(data))
    r[8] = 0x80
    r[9] = req[9]  # flag echoed (0x00 wired, 0x80 wireless)
    r[10] = req[10]  # command
    r[11] = 0x01  # response id
    n = max(1, min(len(data), 48))
    r[12] = n
    if data:
        r[13:13 + min(len(data), 48)] = data[:48]
    c = 0
    for b in r[1:62]:
        c ^= b
    r[62] = c
    return bytes(r)


def kraken_exchange(path, req):
    req = bytes(req)
    cmd = req[10]
    flag = req[9]
    pid = BY_PATH.get(path, {}).get("product_id", 0)
    if pid == 0x056C and flag == 0x80 and cmd == 0x20:
        return k64_reply(req, bytes([0x01]))  # dongle reports linked headset
    if cmd in (0x02, 0xE8, 0xC1, 0xC0, 0x93, 0x95, 0x96, 0x98, 0x99, 0xE4, 0xE9, 0x9E, 0xAC, 0x04):
        val = req[13] if req[12] >= 1 else 0xFF
        return k64_reply(req, bytes([val]))
    # GET commands: plausible current values
    if cmd == 0x20:  # link
        return k64_reply(req, bytes([0x01]))
    if cmd == 0x40:  # chroma
        return k64_reply(req, bytes([0x01]))
    if cmd == 0x41:  # brightness
        return k64_reply(req, bytes([0x7F]))
    if cmd == 0x15:  # EQ bands: 10 signed dB values
        return k64_reply(req, bytes([0x00] * 10))
    if cmd == 0x13:  # EQ preset
        return k64_reply(req, bytes([0x07]))
    if cmd == 0x16:  # mic EQ preset
        return k64_reply(req, bytes([0x01]))
    if cmd == 0x18:  # sidetone enable
        return k64_reply(req, bytes([0x00]))
    if cmd == 0x19:  # sidetone level
        return k64_reply(req, bytes([0x00]))
    if cmd == 0x55:  # mic mute
        return k64_reply(req, bytes([0x00]))
    if cmd == 0x1E:  # speaker EQ status
        return k64_reply(req, bytes([0x00]))
    if cmd == 0xE5:  # game/chat balance
        return k64_reply(req, bytes([10]))
    if cmd == 0x2C:  # wireless timeout minutes
        return k64_reply(req, bytes([30]))
    if cmd == 0x21:  # battery
        return k64_reply(req, bytes([80]))
    if cmd == 0x02:  # firmware
        return k64_reply(req, bytes([0x01, 0x02, 0x03, 0x04]))
    if cmd == 0x00:  # serial
        return k64_reply(req, b"SYN-FAKE-0001")
    return k64_reply(req, bytes([0x01]))


def handle(op, path, payload):
    with LOCK:
        key = (op, path)
        STATS[key] = STATS.get(key, 0) + 1
    if op == 1:
        return xfer_list(payload)
    if op == 9:
        return xfer_name(path, payload)
    if op == 10:
        return xfer_caps(path, payload)
    if path not in BY_PATH:
        return 1, b"unknown interface"
    if op == 2:
        log(f"op2 Razer 90-byte feature exchange {path} ({len(payload)} bytes)")
        return 0, razer90(path, bytes(payload))
    if op == 3:
        log(f"op3 Logitech HID++ {path} dev {payload[1] if len(payload) > 1 else 0} feature {payload[2] if len(payload) > 2 else 0} fn {(payload[3] >> 4) if len(payload) > 3 else 0}")
        return 0, logitech(path, payload)
    if op == 4:
        log(f"op4 RedDragon EVision {path} cmd 0x{payload[3]:02X} len {payload[4] if len(payload) > 4 else 0} off 0x{(payload[5] if len(payload) > 5 else 0):02X}")
        return 0, reddragon(path, payload)
    if op == 5:
        log(f"op5 HID output report {path} ({len(payload)} bytes)")
        return 0, b""
    if op == 6:
        log(f"op6 Kraken send {path} cmd 0x{payload[10]:02X} flag 0x{payload[9]:02X}")
        return 0, b""
    if op == 7:
        log(f"op7 Kraken exchange {path} cmd 0x{payload[10]:02X} flag 0x{payload[9]:02X}")
        return 0, kraken_exchange(path, payload)
    return 1, f"unknown op {op}".encode()


def serve_client(conn):
    try:
        head = conn.recv(7)
        if len(head) != 7:
            return
        op = head[0]
        plen = struct.unpack("<H", head[1:3])[0]
        dlen = struct.unpack("<I", head[3:7])[0]
        data = b""
        while len(data) < plen + dlen:
            chunk = conn.recv(plen + dlen - len(data))
            if not chunk:
                break
            data += chunk
        path = data[:plen].decode(errors="replace")
        payload = data[plen:plen + dlen]
        status, body = handle(op, path, payload)
        conn.sendall(struct.pack("<BI", status, len(body)) + body)
    except Exception as e:  # keep serving other requests
        log(f"socket error: {e}")
    finally:
        try:
            conn.close()
        except OSError:
            pass


def main():
    try:
        os.unlink(SOCK)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(SOCK)
    os.chmod(SOCK, 0o666)
    srv.listen(32)
    log(f"fake HID server listening on {SOCK} ({len(IFACES)} interfaces)")
    try:
        while True:
            conn, _ = srv.accept()
            threading.Thread(target=serve_client, args=(conn,), daemon=True).start()
    except KeyboardInterrupt:
        pass
    finally:
        try:
            os.unlink(SOCK)
        except OSError:
            pass
        log("--- request stats ---")
        for (op, path), n in sorted(STATS.items()):
            log(f"op {op} {path or '(list)'}: {n}")


if __name__ == "__main__":
    main()
