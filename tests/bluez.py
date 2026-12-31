"""Exercise the daemon on a private D-Bus with a powered adapter and offline devices."""
import json
import os
from pathlib import Path
import queue
import subprocess
import tempfile
import sys
import threading
import time

import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

if not __debug__:
    raise SystemExit("Run these tests with Python assertions enabled")

if __name__ == "__main__":
    os.chdir(os.path.dirname(os.path.abspath(__file__)))
    with tempfile.TemporaryDirectory() as data:
        services = Path(data, "dbus-1", "services")
        services.mkdir(parents=True)
        # Only the simulated BlueZ can be activated.
        config = Path(data, "session.conf")
        config.write_text(Path("session.conf").read_text().replace(
            "</busconfig>", f"<servicedir>{services}</servicedir></busconfig>"))
        for startup, vanish in ((True, False), (False, False), (False, True)):
            service = services / "org.bluez.service"
            service.write_text(
                f"[D-BUS Service]\nName=org.bluez\nExec={sys.executable} -B -c 'from bluez import activate; activate()'\n")
            if not startup:
                service.rename(service.with_suffix(".disabled"))
            subprocess.run(["dbus-run-session", f"--config-file={config}", "--", sys.executable, "-B", "-c",
                            f"from bluez import run; run({startup}, {vanish})"],
                           env=dict(os.environ, XDG_DATA_HOME=data, PYTHONPATH=os.getcwd()), check=True)
    sys.exit()

DBusGMainLoop(set_as_default=True)
props = "org.freedesktop.DBus.Properties"
adapter = "org.bluez.Adapter1"
device = "org.bluez.Device1"
objects = {}
owners = set()


class Bluez(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.DBus.ObjectManager", signature="oas")
    def InterfacesRemoved(self, path, interfaces):
        for interface in interfaces:
            del objects[path][interface]

    @dbus.service.method("org.freedesktop.DBus.ObjectManager", out_signature="a{oa{sa{sv}}}", sender_keyword="sender")
    def GetManagedObjects(self, sender=None):
        owners.add(sender)
        return objects


class Node(dbus.service.Object):
    def __init__(self, bus, path, interface, **values):
        super().__init__(bus, path)
        self.values = values
        self.interface = interface
        objects[path] = {interface: values}

    @dbus.service.method(device, in_signature="", out_signature="")
    def Connect(self):
        self.change(Alias="Connecting")
        time.sleep(0.05)

    @dbus.service.method(props, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        if getattr(self, "vanish_at", None) == name:
            raise dbus.exceptions.DBusException("Object removed", name="org.freedesktop.DBus.Error.UnknownObject")
        return self.values[name]

    @dbus.service.signal(props, signature="sa{sv}as")
    def PropertiesChanged(self, interface, values, invalidated):
        pass

    def change(self, **values):
        self.values.update(values)
        self.PropertiesChanged(self.interface, values, [])


def expect(status, seconds=2, **fields):
    deadline = time.monotonic() + seconds
    name = "io.github.Lucenx9.PlasmaPods"
    while True:
        reply = subprocess.run(["busctl", "--user", "--json=short", "call", name,
                                "/PlasmaPods", name, "Wait", "s", ""],
                               capture_output=True, timeout=2)
        if reply.returncode == 0:
            raw = json.loads(reply.stdout)["data"][0]
            state = json.loads(raw) if raw else None
            if state and state["status"] == status:
                actual = {key: state[key] for key in fields}
                assert actual == fields, (actual, fields)
                return state
        assert time.monotonic() < deadline, (status, reply.stdout, reply.stderr)
        time.sleep(0.03)


def simulated_adapter(bus):
    root = Bluez(bus, "/")
    radio = Node(bus, "/org/bluez/hci0", adapter, Powered=False)
    objects["/org/bluez/hci0"]["org.bluez.Media1"] = {}
    uuid = "74ec2172-0bad-4d01-8f77-997b2be0722a"
    buds = [Node(bus, f"/org/bluez/hci0/dev_00_11_22_33_44_0{i}", device, Alias=f"Pair {i}",
                 Paired=False, Connected=False, UUIDs=dbus.Array([uuid], signature="s")) for i in range(2)]
    return root, radio, buds


def activate():
    bus = dbus.SessionBus()
    root, radio, buds = simulated_adapter(bus)
    radio.values["Powered"] = True
    bus.request_name("org.bluez")
    GLib.MainLoop().run()


def verify_power_cycle(root, radio):
    # Losing another interface must not silence Adapter1 power events.
    root.InterfacesRemoved("/org/bluez/hci0", ["org.bluez.Media1"])
    radio.change(Powered=False)
    expect("radio")
    radio.change(Powered=True)
    expect("offline")


def verify_overlapping_reads(bus, radio, uuids):
    radio.change(Powered=False)
    expect("radio")
    pending = []

    class Nearby(Node):
        @dbus.service.method(props, in_signature="ss", out_signature="v", async_callbacks=("reply", "error"))
        def Get(self, interface, name, reply, error):
            value = super().Get(interface, name)
            if name != "Paired":
                return reply(value)
            if len(pending) < 32:
                # A serial scan cannot fill the window. Reply in reverse order.
                pending.append(reply)
                if len(pending) == 32:
                    for send in reversed(pending):
                        send(False)
                return
            if self is nearby[-1] and not value:
                # This device had to wait for a slot. Its first read races pairing.
                self.change(Paired=True)
            reply(value)

    nearby = [Nearby(bus, f"/org/bluez/hci0/dev_02_00_00_00_00_{i:02X}", device,
                     Paired=False, Connected=False, Alias=f"Nearby {i}", UUIDs=uuids) for i in range(33)]
    radio.change(Powered=True)
    snapshot = expect("multiple")
    assert snapshot["pairs"][1]["name"] == "Nearby 32"


def verify_scan_preferences(bus, bud, command):
    reads = queue.Queue()

    class Delayed(Node):
        @dbus.service.method(props, in_signature="ss", out_signature="v", async_callbacks=("reply", "error"))
        def Get(self, interface, name, reply, error):
            if name == "Paired" and self.delay:
                reads.put((reply, error))
            else:
                reply(super().Get(interface, name))

    slow = Delayed(bus, "/org/bluez/hci0/dev_00_11_22_33_44_03", device, Paired=False)
    slow.delay = True
    previous = expect("offline")
    bud.change(Alias="Renamed")
    for status, language in (("offline", 1), ("radio", 2)):
        reply, error = reads.get(timeout=2)
        # Keep the read pending until the edit is visible to Wait.
        result = subprocess.run(command + ["language", str(language), "--json=short"], check=True,
                                capture_output=True, timeout=2, text=True)
        snapshot = expect(status, language=language, current=previous["current"], pairs=previous["pairs"],
                          sessionRevision=previous["sessionRevision"])
        assert snapshot["revision"] == int(json.loads(result.stdout)["data"][0]) > previous["revision"]
        if status == "offline":
            error(dbus.exceptions.DBusException("Read failed", name="org.bluez.Error.Failed"))
            previous = expect("radio", current=None, pairs=[])
            subprocess.run(command + ["refresh", "1"], check=True, capture_output=True, timeout=2)
        else:
            slow.delay = False
            reply(False)
    expect("offline", name="Renamed", language=2)


def verify_retry(bus, command):
    # Make activation possible only now. An in-flight query during daemon
    # replacement must not race the mock owner or satisfy the Retry test.
    service = Path(os.environ["XDG_DATA_HOME"], "dbus-1", "services", "org.bluez.service")
    service.with_suffix(".disabled").rename(service)
    bus.call_blocking("org.freedesktop.DBus", "/org/freedesktop/DBus",
                      "org.freedesktop.DBus", "ReloadConfig", "", ())
    assert not bus.name_has_owner("org.bluez")
    subprocess.run(command + ["refresh", "1"], check=True, capture_output=True, timeout=2)
    expect("unpaired")


def write_conversation_settings(tmp):
    config = Path(tmp, "plasmapods", "preferences.json")
    config.parent.mkdir()
    config.write_text(json.dumps(dict(pause=True, popup=True, devices={
        "00:11:22:33:44:00": dict(pause=False, popup=True, duck_mode=3, duck=25, duck_resume=True),
        "00:11:22:33:44:01": dict(pause=True, popup=True, duck_mode=2, duck=100, duck_resume=True),
    })))


def run(startup, vanish):
    os.chdir("..")
    bus = dbus.SessionBus()
    if not startup:
        bluez = dbus.service.BusName("org.bluez", bus=bus, do_not_queue=True)
    root, radio, buds = simulated_adapter(bus)
    loop = GLib.MainLoop()
    threading.Thread(target=loop.run, daemon=True).start()
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, XDG_CONFIG_HOME=tmp, DBUS_SYSTEM_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"])
        write_conversation_settings(tmp)
        with subprocess.Popen(["target/debug/plasmapods"], env=env) as daemon:
            try:
                if startup:
                    expect("unpaired")
                    print("Verified BlueZ activation on startup")
                    return
                expect("radio")
                radio.change(Powered=True)
                expect("unpaired")
                # Nearby devices may vanish after enumeration, even during Pair::read.
                transient = Node(bus, "/org/bluez/hci0/dev_00_11_22_33_44_02", device,
                                 Paired=True, Alias="Transient", UUIDs=buds[0].values["UUIDs"])
                transient.vanish_at = "Paired"
                buds[0].change(Paired=True)
                expect("offline", name="Pair 0", pause=False, duckMode=0, duck=0, duckResume=False)
                transient.vanish_at = "Connected"
                name = "io.github.Lucenx9.PlasmaPods"
                command = ["busctl", "--user", "call", name, "/PlasmaPods", name, "Set", "ss"]
                connect = command + ["connect", "1"]
                subprocess.run(connect, check=True, capture_output=True, timeout=2)
                buds[1].change(Paired=True)
                snapshot = expect("multiple")
                assert [p["name"] for p in snapshot["pairs"]] == ["Connecting", "Pair 1"]
                assert "00:11:22" not in json.dumps(snapshot)
                ids = [p["id"] for p in snapshot["pairs"]]
                assert ids[0] != ids[1] and snapshot["current"] is None
                assert subprocess.run(command+["select","missing"],capture_output=True,timeout=2).returncode != 0
                subprocess.run(command+["select",ids[1]],check=True,capture_output=True,timeout=2)
                assert buds[1].values["Alias"] == "Connecting"
                assert subprocess.run(connect, capture_output=True, timeout=2).returncode != 0
                buds[0].change(Paired=False)
                expect("offline", current=ids[1], duckMode=2, duck=0, duckResume=True)
                assert subprocess.run(command+["select",ids[0]],capture_output=True,timeout=2).returncode != 0
                assert len(owners) == 1, owners
                # During shutdown the adapter can disappear before BlueZ gives up its name.
                if vanish:
                    radio.vanish_at = "Powered"
                    radio.change(Powered=False)
                    expect("radio")
                bus.release_name("org.bluez")
                expect("radio")
                objects.clear()
                replacement = dbus.SessionBus(private=True)
                root, radio, buds = simulated_adapter(replacement)
                radio.values["Powered"] = True
                buds[1].values["Paired"] = True
                replacement.request_name("org.bluez")
                expect("offline")
                verify_power_cycle(root, radio)
                if not vanish:
                    verify_scan_preferences(replacement, buds[1], command)
                    verify_overlapping_reads(replacement, radio, buds[1].values["UUIDs"])
                assert len(owners) == 1, owners
                replacement.release_name("org.bluez")
                expect("radio")
                verify_retry(bus, command)
                print("Verified BlueZ events, daemon restart, device selection and activation on Retry")
            finally:
                daemon.terminate()
                loop.quit()
