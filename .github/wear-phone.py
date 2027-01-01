#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A made-up phone for the watch app in an emulator: it pairs and lets a made-up run follow the buttons of the watch."""
import asyncio
import glob
import os
import sys
import tempfile

from bumble.core import UUID
from bumble.device import Device, Peer
from bumble.hci import Address
from bumble.pairing import PairingConfig, PairingDelegate
from bumble.transport import open_transport

OWN = "0000fa5{}-7d1c-4b8e-9c55-61d2b0c4a7e3"
WISHES = ["hello", "start", "pause", "resume", "lap", "finish", "show"]


def say(*words):
    print(*words, flush=True)


def port():
    places = [os.environ.get("XDG_RUNTIME_DIR", ""), tempfile.gettempdir(), "/tmp", *glob.glob("/tmp/android-*")]
    for place in places:
        path = os.path.join(place, "netsim.ini")
        if place and os.path.exists(path):
            return dict(line.strip().split("=", 1) for line in open(path) if "=" in line)["grpc.port"]
    raise SystemExit("The radio of the emulator was not found")


async def main(seconds):
    transport = await open_transport(f"android-netsim:localhost:{port()},name=phone")
    phone = Device.with_hci("Sample Phone", Address("C9:11:22:33:44:55"), transport.source, transport.sink)
    phone.pairing_config_factory = lambda _: PairingConfig(
        sc=True, mitm=False, bonding=True, delegate=PairingDelegate(PairingDelegate.NO_OUTPUT_NO_INPUT)
    )
    await phone.power_on()
    found = asyncio.get_running_loop().create_future()

    def seen(advertisement):
        services = (advertisement.data.get(3) or []) + (advertisement.data.get(2) or [])
        if UUID.from_16_bits(0x180D) in services and not found.done():
            found.set_result(advertisement.address)

    phone.on("advertisement", seen)
    await phone.start_scanning(active=True, filter_duplicates=False)
    address = await asyncio.wait_for(found, 90)
    await phone.stop_scanning()
    link = await phone.connect(address)
    say("connected", address)
    watch = Peer(link)
    await watch.request_mtu(200)
    await watch.discover_services()
    await watch.discover_characteristics()
    tell = watch.get_characteristics_by_uuid(UUID(OWN.format(1)))[0]
    wish = watch.get_characteristics_by_uuid(UUID(OWN.format(2)))[0]
    beat = watch.get_characteristics_by_uuid(UUID.from_16_bits(0x2A37))[0]
    for one in (wish, beat):
        await one.discover_descriptors()
    await link.pair()
    say("paired", link.is_encrypted)
    run = {"phase": "ready", "seconds": 1690.0, "metres": 5190.0, "shown": False}

    async def write():
        lines = [run["phase"], str(int(run["seconds"])), "Morning run"]
        if run["phase"] != "ready":
            lines += ["@on" if run["shown"] else "@off", f"{run['metres'] / 1000:.2f} km", "5:26 /km"]
        await tell.write_value("\n".join(lines).encode(), with_response=True)

    def wished(value):
        name = WISHES[value[0]]
        say("wish", name)
        phases = {"start": "running", "pause": "paused", "resume": "running", "finish": "finished"}
        run["phase"] = phases.get(name, run["phase"])
        run["shown"] ^= name == "show"
        asyncio.ensure_future(write())

    await beat.subscribe(lambda value: say("beat", value[1]))
    await wish.subscribe(wished)
    for _ in range(seconds // 2):
        if run["phase"] == "running":
            run["seconds"] += 2
            run["metres"] += 6.1
        await write()
        await asyncio.sleep(2)
    await link.disconnect()


asyncio.run(main(int(sys.argv[1])))
