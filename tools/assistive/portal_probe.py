"""Ask the running portal for its public D-Bus interfaces on the hosted desktop."""

import subprocess
import xml.etree.ElementTree as ET

from tools.assistive import runner_only

PORTAL = "org.freedesktop.portal.IBus"
ROOT = "/org/freedesktop/IBus"
CONTEXT = "org.freedesktop.IBus.InputContext"


def describe(xml):
    result = {}
    for interface in ET.fromstring(xml).findall("interface"):
        name = interface.attrib["name"]
        result[name] = {}
        for item in interface:
            if item.tag == "method":
                args = item.findall("arg")
                incoming = "".join(a.attrib["type"] for a in args if a.get("direction", "in") == "in")
                outgoing = "".join(a.attrib["type"] for a in args if a.get("direction") == "out")
                result[name][item.attrib["name"]] = incoming + " -> " + outgoing
            elif item.tag == "property":
                result[name][item.attrib["name"]] = item.attrib["access"] + " " + item.attrib["type"]
    return result


def probe():
    runner_only.require()
    from gi.repository import Gio, GLib

    # Keep one connection from creation through introspection. Context
    # lifetime is tied to the calling unique name.
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)

    def call(path, interface, method, args=None, destination=PORTAL):
        return bus.call_sync(destination, path, interface, method, args, None,
                             Gio.DBusCallFlags.NONE, 5000, None).unpack()

    def inspect(path):
        xml, = call(path, "org.freedesktop.DBus.Introspectable", "Introspect")
        interfaces = describe(xml)
        print(path, interfaces, flush=True)
        return interfaces

    inspect(ROOT)
    dbus = "org.freedesktop.DBus"
    owner, = call("/org/freedesktop/DBus", dbus, "GetNameOwner", GLib.Variant("(s)", (PORTAL,)), dbus)
    pid, = call("/org/freedesktop/DBus", dbus, "GetConnectionUnixProcessID",
                GLib.Variant("(s)", (owner,)), dbus)
    process = subprocess.check_output(["ps", "-p", str(pid), "-o", "comm="], text=True, timeout=3)
    print(PORTAL, owner, pid, process.strip(), flush=True)
    path, = call(ROOT, "org.freedesktop.IBus.Portal", "CreateInputContext",
                 GLib.Variant("(s)", ("Div probe",)))
    interfaces = inspect(path)
    context = interfaces[CONTEXT]
    print("ClientCommitPreedit", context.get("ClientCommitPreedit", "not advertised"), flush=True)
    if context.get("ClientCommitPreedit", "").startswith("read"):
        print("ClientCommitPreedit default", call(path, "org.freedesktop.DBus.Properties", "Get",
              GLib.Variant("(ss)", (CONTEXT, "ClientCommitPreedit"))), flush=True)
    for method, args in [("SetCapabilities", GLib.Variant("(u)", (9,))),
                         ("FocusIn", None), ("FocusOut", None)]:
        call(path, CONTEXT, method, args)
        print(method, "accepted", flush=True)
    service = "org.freedesktop.IBus.Service"
    if "Destroy" in interfaces.get(service, {}):
        call(path, service, "Destroy")
        print("Service.Destroy accepted", flush=True)
    else:
        print("Closing the owning connection", flush=True)
    bus.close_sync(None)


if __name__ == "__main__":
    probe()
