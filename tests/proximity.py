"""End-to-end BLE proximity on an isolated bus. No Bluetooth or wallet services are used."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import dbus.service
import dbus.lowlevel as wire
from contextlib import contextmanager
from gi.repository import GLib

from bluez import Bluez, Node, adapter, device

MANAGER = "org.bluez.AdvertisementMonitorManager1"
MONITOR = "org.bluez.AdvertisementMonitor1"
WALLET = "org.kde.KWallet"
DESKTOP = "org.freedesktop.Notifications"
LOGIN = "org.freedesktop.login1.Manager"
APP = "io.github.Lucenx9.PlasmaPods"
BLE = "/org/bluez/hci0/dev_51_52_53_6B_EC_81"
PAIR = "00:11:22:33:44:00"


class Radio(Node):
    @dbus.service.method(MANAGER, in_signature="o", out_signature="", sender_keyword="sender")
    def RegisterMonitor(self, path, sender=None):
        self.monitors.append((sender, path))

    @dbus.service.method(MANAGER, in_signature="o", out_signature="")
    def UnregisterMonitor(self, path):
        self.removed.append(path)


class Advertiser(Node):
    reads = 0

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        value = super().Get(interface, name)
        if name == "ManufacturerData":
            self.reads += 1
        return value


class Buds(Node):
    attempts = 0

    @dbus.service.method(device, in_signature="", out_signature="")
    def Connect(self):
        self.attempts += 1


class Wallet(dbus.service.Object):
    present = True
    locked = False

    @dbus.service.method(WALLET, in_signature="", out_signature="s")
    def localWallet(self):
        return "temporary"

    @dbus.service.method(WALLET, in_signature="sss", out_signature="b")
    def keyDoesNotExist(self, wallet, folder, key):
        # KWallet also returns true when listing a locked wallet fails.
        return self.locked or not self.present

    @dbus.service.method(WALLET, in_signature="sxs", out_signature="i")
    def open(self, name, window, app):
        return 2

    @dbus.service.method(WALLET, in_signature="isss", out_signature="ay")
    def readEntry(self, handle, folder, key, app):
        assert key == PAIR and folder == app == "PlasmaPods"
        return dbus.ByteArray(bytes(range(1, 33)) if self.present else b"")

    @dbus.service.method(WALLET, in_signature="isss", out_signature="b")
    def hasEntry(self, handle, folder, key, app):
        # A failed listEntries also looks like an absent key.
        return self.present and not self.locked

    @dbus.service.method(WALLET, in_signature="isss", out_signature="i")
    def removeEntry(self, handle, folder, key, app):
        assert key == PAIR
        if self.locked:
            return -1
        if not self.present:
            return -3
        self.present = False
        return 0

    @dbus.service.method(WALLET, in_signature="i", out_signature="b")
    def isOpen(self, handle):
        return not self.locked

    @dbus.service.method(WALLET, in_signature="ibs", out_signature="i")
    def close(self, handle, force, app):
        return 0


class Popup:
    def __init__(self, bus):
        self.messages = []
        bus.add_message_filter(self.receive)

    def receive(self, bus, message):
        if not message.is_method_call(DESKTOP, "Notify"):
            return wire.HANDLER_RESULT_NOT_YET_HANDLED
        assert message.get_signature() == "susssasa{sv}i"
        self.messages.append(message.get_args_list()[4])
        reply = wire.MethodReturnMessage(message)
        reply.append(1, signature="u")
        bus.send_message(reply)
        return wire.HANDLER_RESULT_HANDLED


class Login(dbus.service.Object):
    @dbus.service.signal(LOGIN, signature="b")
    def PrepareForSleep(self, state):
        pass


def wait(check, seconds=5):
    deadline = time.monotonic() + seconds
    while not check():
        assert time.monotonic() < deadline, "Timed out waiting for isolated proximity event"
        time.sleep(0.01)


def discovery(bus, radio, index):
    wait(lambda: len(radio.monitors) > index)
    sender, path = radio.monitors[index]
    manager = bus.get_object(sender, path, introspect=False)

    def registered():
        nodes = manager.GetManagedObjects(dbus_interface="org.freedesktop.DBus.ObjectManager")
        for interfaces in nodes.values():
            if MONITOR in interfaces:
                patterns = interfaces[MONITOR]["Patterns"]
                assert any(offset == 0 and kind == 0xff and bytes(prefix) == b"\x4c\x00"
                           for offset, kind, prefix in patterns)
        return [p for p, v in nodes.items() if MONITOR in v]

    wait(registered)
    target = bus.get_object(sender, registered()[0], introspect=False)
    target.Activate(dbus_interface=MONITOR)
    target.DeviceFound(dbus.ObjectPath(BLE), dbus_interface=MONITOR)
    return path


@contextmanager
def daemon(env):
    with subprocess.Popen(["target/debug/plasmapods"], env=env) as process:
        try:
            yield
        finally:
            process.terminate()


class Sandbox:
    def __init__(self, bus):
        self.bus = bus
        self._names = [
            dbus.service.BusName(name, bus=bus, do_not_queue=True)
            for name in ("org.freedesktop.login1", "org.bluez", "org.kde.kwalletd6", DESKTOP)
        ]
        self._root = Bluez(bus, "/")
        self.radio = Radio(bus, "/org/bluez/hci0", adapter, Powered=True)
        self.radio.monitors, self.radio.removed = [], []
        self.buds = Buds(
            bus,
            "/org/bluez/hci0/dev_00_11_22_33_44_00",
            device,
            Alias="Pair Zero",
            Paired=True,
            Connected=False,
            UUIDs=dbus.Array(["74ec2172-0bad-4d01-8f77-997b2be0722a"], signature="s"),
        )
        # Same synthetic AES test vector as src/proximity/wire.rs.
        packet = bytes.fromhex(
            "07 19 01 14 20 20 00 00 00 00 00 b6 b9 b5 d9 f7 99 1c 9b 29 b0 6d 3d 77 76 f4 1b"
        )
        self.packet = packet
        self._ble = Advertiser(
            bus,
            BLE,
            device,
            Paired=False,
            AddressType="random",
            ManufacturerData=dbus.Dictionary(
                {dbus.UInt16(76): dbus.ByteArray(packet)}, signature="qv"
            ),
        )
        self.wallet = Wallet(bus, "/modules/kwalletd6")

        self.popup = Popup(bus)
        self.login = Login(bus, "/org/freedesktop/login1")

    def missing_keys(self, env):
        self.wallet.present = False
        with daemon(env):
            wait(lambda: self.popup.messages)
            assert "keys" in self.popup.messages[0]
            assert not self.radio.monitors and not self.buds.attempts

    def default_notice(self, env):
        self.wallet.present = True
        self.popup.messages.clear()
        with daemon(env):
            discovery(self.bus, self.radio, 0)
            wait(lambda: self.popup.messages)
            assert "47%" in self.popup.messages[0] and "90%" in self.popup.messages[0]
            assert not self.buds.attempts

    def advertise(self, data):
        self._ble.change(ManufacturerData=dbus.Dictionary(
            {dbus.UInt16(76): dbus.ByteArray(bytes(data))}, signature="qv"
        ))

    def busy_then_free(self, env, *, resume=False):
        self.popup.messages.clear()
        busy = bytearray(self.packet)
        busy[10] = 1
        self.advertise(busy)
        index = len(self.radio.monitors)
        with daemon(env):
            active = discovery(self.bus, self.radio, index)
            wait(lambda: self.popup.messages)
            assert not self.buds.attempts
            app = self.bus.get_object(APP, "/PlasmaPods", introspect=False)

            def levels():
                state = json.loads(app.Wait("", dbus_interface=APP))
                return state["nearby"].get(state["current"], {}).get("levels")

            if resume:
                self.login.PrepareForSleep(False)
                wait(lambda: active in self.radio.removed)
                self.advertise(self.packet)
                reads = self._ble.reads
                discovery(self.bus, self.radio, index + 1)
                # The monitor subscribes before reading the initial ManufacturerData.
                wait(lambda: self._ble.reads > reads)
                closed = bytearray(self.packet)
                closed[8] = 8
                self.advertise(closed)
                wait(lambda: levels() == [47, 90, None])
                assert not self.buds.attempts
            self.advertise(self.packet)
            wait(lambda: self.buds.attempts == 1)
            flipped = bytearray(self.packet)
            flipped[5] = 0
            self.advertise(flipped)
            wait(lambda: levels() == [90, 47, None])
            assert self.buds.attempts == 1
            assert len(self.popup.messages) == 1
        self.advertise(self.packet)
        self.buds.attempts = 0

    def put_on(self, env):
        self.advertise(self.packet)
        self.buds.attempts = 0
        index = len(self.radio.monitors)
        with daemon(env):
            discovery(self.bus, self.radio, index)
            wait(lambda: self.buds.attempts == 1)
            # The first attempt left the pair disconnected. The same address goes into an ear.
            worn = bytearray(self.packet)
            worn[5] |= 0x02
            worn[8] = 8
            self.advertise(worn)
            wait(lambda: self.buds.attempts == 2)
        self.advertise(self.packet)
        self.buds.attempts = 0

    def nearby(self, env):
        self.wallet.present = True
        self.popup.messages.clear()
        index = len(self.radio.monitors)
        with daemon(env):
            active = discovery(self.bus, self.radio, index)
            wait(lambda: self.buds.attempts == 1)
            assert len(self.popup.messages) == 1
            self.popup.messages.clear()
            resumed = self.check_lid_and_resume(active)
            self.disable(resumed)

    def check_lid_and_resume(self, active):
        app = self.bus.get_object(APP, "/PlasmaPods", introspect=False)

        def snapshot():
            state = json.loads(app.Wait("", dbus_interface=APP))
            assert state["device"]["levels"] == [None] * 3 and PAIR not in json.dumps(state)
            return state["nearby"][state["current"]]

        def report(lid, flip=False, *, combined=False):
            data = bytearray(self.packet)
            data[8] = lid
            if flip:
                data[5] = 0
            if combined:
                data[1] |= 0x20
                data = bytes.fromhex("10 01 00") + data + bytes.fromhex("0f 00")
            self.advertise(data)

        assert not json.loads(app.Wait("", dbus_interface=APP))["nearby"], "cached manufacturer data"
        report(0)
        wait(lambda: json.loads(app.Wait("", dbus_interface=APP))["nearby"])
        initial = snapshot()
        assert initial["levels"] == [47, 90, None]
        assert initial["charging"] == [False, True, False]
        assert initial["openedAt"] is None
        assert abs(initial["seenAt"] - time.time() * 1000) < 5000
        report(8, flip=True, combined=True)
        wait(lambda: snapshot()["levels"] == [90, 47, None])
        assert snapshot()["openedAt"] is None
        report(0)
        wait(lambda: snapshot()["openedAt"])
        opened = snapshot()
        assert opened["openedAt"] == opened["seenAt"]
        report(1, flip=True)
        wait(lambda: snapshot()["levels"] == [90, 47, None])
        assert snapshot()["openedAt"] == opened["openedAt"]
        assert not self.popup.messages

        # Wake twice to check that login1 and BLE subscriptions are both renewed.
        for _ in range(2):
            index = len(self.radio.monitors)
            self.login.PrepareForSleep(True)
            report(1)
            wait(lambda: snapshot()["levels"] == [47, 90, None])
            assert len(self.radio.monitors) == index and active not in self.radio.removed

            self.login.PrepareForSleep(False)
            wait(lambda: active in self.radio.removed)
            active = discovery(self.bus, self.radio, index)

            # DeviceFound returns before BlueZ has installed its signal listener.
            def fresh_reading():
                report(1, flip=True, combined=True)
                return snapshot()["levels"] == [90, 47, None]

            wait(fresh_reading)
            assert snapshot()["openedAt"] == opened["openedAt"]
            assert not self.popup.messages and self.buds.attempts == 1
        return active

    def disable(self, resumed):
        app = self.bus.get_object(APP, "/PlasmaPods", introspect=False)
        state = json.loads(app.Wait("", dbus_interface=APP))
        assert state["device"]["levels"] == [None] * 3 and PAIR not in json.dumps(state)
        app.Set("forget", state["current"], dbus_interface=APP)
        assert not json.loads(app.Wait("", dbus_interface=APP))["nearby"]
        wait(lambda: not self.wallet.present and resumed in self.radio.removed)
        wait(lambda: self.popup.messages)
        assert "removed" in self.popup.messages[0] and self.buds.attempts == 1

    @staticmethod
    def reject_unreadable_settings(app, target, cfg, history):
        original = cfg.read_bytes()
        cfg.write_text("{")
        try:
            app.SetFor(target, "forgetPair", target, dbus_interface=APP)
        except dbus.DBusException as error:
            assert "Could not save settings" in str(error)
        else:
            raise AssertionError("Replaced unreadable settings")
        assert cfg.read_text() == "{" and history.exists()
        cfg.write_bytes(original)

    def delayed_removal(self, env):
        second = Node(self.bus, "/org/bluez/hci0/dev_00_11_22_33_44_01", device,
                      Alias="Pair One", Paired=True, Connected=False,
                      UUIDs=dbus.Array(["74ec2172-0bad-4d01-8f77-997b2be0722a"], signature="s"))
        pending = []

        def hold_deletion(bus, message):
            if not message.is_method_call(WALLET, "removeEntry"):
                return wire.HANDLER_RESULT_NOT_YET_HANDLED
            assert message.get_args_list()[2] == "00:11:22:33:44:01"
            pending.append(wire.MethodReturnMessage(message))
            return wire.HANDLER_RESULT_HANDLED

        self.bus.add_message_filter(hold_deletion)
        index = len(self.radio.monitors)
        client = dbus.bus.BusConnection(env["DBUS_SESSION_BUS_ADDRESS"], mainloop=dbus.mainloop.NULL_MAIN_LOOP)
        with daemon(env):
            discovery(self.bus, self.radio, index)
            app = client.get_object(APP, "/PlasmaPods", introspect=False)

            def state():
                return json.loads(app.Wait("", dbus_interface=APP))

            ids = {p["name"]: p["id"] for p in state()["pairs"]}
            zero, one = ids["Pair Zero"], ids["Pair One"]

            def fresh(packet, expected):
                self.advertise(packet)
                return state()["nearby"].get(zero, {}).get("levels") == expected

            wait(lambda: fresh(self.packet, [47, 90, None]))
            app.Set("forgetPair", one, dbus_interface=APP)
            wait(lambda: pending)
            discovery(self.bus, self.radio, index + 1)
            flipped = bytearray(self.packet)
            flipped[5] = 0
            wait(lambda: fresh(flipped, [90, 47, None]))
            self.buds.change(Alias="Renamed")
            discovery(self.bus, self.radio, index + 2)
            wait(lambda: fresh(self.packet, [47, 90, None]))
            assert state()["keyRemovals"][one] == "pending"
            self.bus.remove_message_filter(hold_deletion)
            pending[0].append(0, signature="i")
            self.bus.send_message(pending[0])
            wait(lambda: not state()["keyRemovals"])
        self._root.InterfacesRemoved("/org/bluez/hci0/dev_00_11_22_33_44_01", [device])
        second.remove_from_connection()

    def retry_opt_out(self, env, cfg):
        prefs = json.loads(cfg.read_text())
        prefs["devices"][PAIR]["proximity"] = True
        cfg.write_text(json.dumps(prefs))
        self.wallet.present = self.wallet.locked = True
        client = dbus.bus.BusConnection(env["DBUS_SESSION_BUS_ADDRESS"], mainloop=dbus.mainloop.NULL_MAIN_LOOP)
        for restart in (False, True):
            with daemon(env):
                wait(lambda: client.name_has_owner(APP))
                app = client.get_object(APP, "/PlasmaPods", introspect=False)

                def state():
                    return json.loads(app.Wait("", dbus_interface=APP))

                wait(lambda: state()["status"] == "offline")
                target = state()["current"]
                if not restart:
                    app.SetFor(target, "forget", target, dbus_interface=APP)
                wait(lambda: state()["keyRemovals"].get(target) == "failed")
                assert not state()["proximity"] and self.wallet.present
                if restart:
                    self.wallet.locked = False
                    app.SetFor(target, "retryKeys", target, dbus_interface=APP)
                    wait(lambda: not self.wallet.present and not state()["keyRemovals"])
                    assert json.loads(cfg.read_text())["devices"][PAIR]["pause"] == prefs["devices"][PAIR]["pause"]
            wait(lambda: not client.name_has_owner(APP))

    def forget_pair(self, env, cfg):
        other = "00:11:22:33:44:01"
        prefs = json.loads(cfg.read_text())
        folder = Path(env["XDG_STATE_HOME"], "plasmapods", "history")
        folder.mkdir(parents=True, exist_ok=True)
        for key in (PAIR, other):
            prefs["devices"][key] = dict(pause=False, popup=True, history=True)
            prefs["controls"][key] = dict(level=35)
            prefs["profiles"][key] = [dict(settings=dict(mode=3), app=None)] * 4
            (folder / f"{key}.json").write_text("[]")
        prefs["devices"][PAIR]["proximity"] = True
        cfg.write_text("{")
        self.wallet.present = self.wallet.locked = True
        # Blocking widget calls must not hold the connection serving BlueZ and KWallet.
        client = dbus.bus.BusConnection(env["DBUS_SESSION_BUS_ADDRESS"], mainloop=dbus.mainloop.NULL_MAIN_LOOP)
        with daemon(env):
            wait(lambda: client.name_has_owner(APP))
            app = client.get_object(APP, "/PlasmaPods", introspect=False)

            def state():
                data = json.loads(app.Wait("", dbus_interface=APP))
                assert PAIR not in json.dumps(data)
                return data

            wait(lambda: state()["status"] == "offline")
            target = state()["current"]
            assert state()["error"] == "Settings unavailable"
            cfg.write_text(json.dumps(prefs))
            self.reject_unreadable_settings(app, target, cfg, folder / f"{PAIR}.json")
            app.SetFor(target, "forgetPair", target, dbus_interface=APP)
            # Forget reads the repaired file, so its saved choices are back in use.
            assert state()["error"] == ""
            wait(lambda: state()["keyRemovals"].get(target) == "failed")
            assert self.wallet.present and self.buds.values["Paired"]
            assert not (folder / f"{PAIR}.json").exists()
            assert (folder / f"{other}.json").exists()
            saved = json.loads(cfg.read_text())
            for group in ("devices", "controls", "profiles"):
                assert PAIR not in saved[group] and other in saved[group]
            assert saved.pop("pending_key_removals") == [PAIR]
        wait(lambda: not client.name_has_owner(APP))
        self.wallet.locked = False
        with daemon(env):
            wait(lambda: client.name_has_owner(APP))
            app = client.get_object(APP, "/PlasmaPods", introspect=False)
            wait(lambda: state()["status"] == "offline")
            target = state()["current"]
            assert state()["keyRemovals"] == {target: "failed"}
            assert self.wallet.present and not state()["proximity"]
            app.SetFor(target, "retryKeys", target, dbus_interface=APP)
            wait(lambda: not self.wallet.present and not state()["keyRemovals"])
            assert json.loads(cfg.read_text()) == saved


def exercise(bus, env):
    sandbox = Sandbox(bus)
    loop = GLib.MainLoop()
    threading.Thread(target=loop.run, daemon=True).start()
    try:
        sandbox.missing_keys(env)
        sandbox.default_notice(env)
        sandbox.delayed_removal(env)
        cfg = Path(env["XDG_CONFIG_HOME"], "plasmapods", "preferences.json")
        settings = json.loads(cfg.read_text())
        settings["devices"][PAIR].update(lid_popup=True, auto_connect=True)
        cfg.write_text(json.dumps(settings))
        sandbox.busy_then_free(env)
        sandbox.busy_then_free(env, resume=True)
        sandbox.put_on(env)
        sandbox.nearby(env)
        sandbox.retry_opt_out(env, cfg)
        sandbox.forget_pair(env, cfg)
        print(
            "Verified isolated BLE monitor, KWallet, lid events, BLE levels, auto-connect at the opening and when put on, wake and opt-out"
        )
    finally:
        loop.quit()


if __name__ == "__main__":
    os.chdir(Path(__file__).resolve().parents[1])
    with tempfile.TemporaryDirectory() as tmp:
        cfg = Path(tmp, "plasmapods", "preferences.json")
        cfg.parent.mkdir()
        opts = dict(pause=False, popup=True, proximity=True)
        cfg.write_text(json.dumps(dict(pause=False, popup=True, language=1, devices={PAIR: opts})))
        env = dict(os.environ, XDG_CONFIG_HOME=tmp, XDG_STATE_HOME=tmp)
        with subprocess.Popen(
            ["dbus-daemon", "--config-file=tests/session.conf", "--nofork", "--print-address=1"],
            stdout=subprocess.PIPE,
            text=True,
            env=env,
        ) as private:
            try:
                address = private.stdout.readline().strip()
                if not address.startswith("unix:"):
                    raise RuntimeError("Private D-Bus unavailable")
                env.update(DBUS_SESSION_BUS_ADDRESS=address, DBUS_SYSTEM_BUS_ADDRESS=address)
                exercise(dbus.bus.BusConnection(address), env)
            finally:
                private.terminate()
