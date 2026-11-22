from ios_agent.devmode import (
    BackendError,
    DevModeWizard,
    DeviceInfo,
    Locked,
    NoDevice,
    NoUsbmuxd,
    NotTrusted,
    PasscodeSet,
    Phase,
    PollConfig,
    State,
)

FAST = PollConfig(tick=0, accept_every=0, watch_cap=1e9)


def dev(v="18.1"):
    return DeviceInfo("iPhone", "iPhone15,2", v, "U")


class Script:
    """Cada metodo consume su cola; el ultimo valor se repite. Exception => se lanza."""

    def __init__(self, **q):
        self.q = {k: list(v) for k, v in q.items()}
        self.calls = []

    def _next(self, name, default):
        self.calls.append(name)
        q = self.q.get(name)
        if not q:
            return default
        v = q.pop(0) if len(q) > 1 else q[0]
        if isinstance(v, Exception):
            raise v
        return v

    async def present(self):
        return self._next("present", True)

    async def detect(self):
        return self._next("detect", dev())

    async def status(self):
        return self._next("status", False)

    async def reveal(self):
        return self._next("reveal", None)

    async def enable(self):
        return self._next("enable", None)

    async def accept(self):
        return self._next("accept", None)


async def collect(gen):
    return [e async for e in gen]


async def test_check_success():
    evs = await collect(DevModeWizard(Script(status=[True]), FAST).check())
    assert evs[-1].state == State.SUCCESS


async def test_check_ready_when_off():
    evs = await collect(DevModeWizard(Script(status=[False]), FAST).check())
    assert evs[-1].state == State.READY and evs[-1].device.ios_version == "18.1"


async def test_check_old_ios_not_needed():
    evs = await collect(DevModeWizard(Script(detect=[dev("15.8")]), FAST).check())
    assert evs[-1].state == State.NOT_NEEDED


async def test_check_locked_retries():
    b = Script(status=[Locked(), Locked(), True])
    evs = await collect(DevModeWizard(b, FAST).check())
    assert [e.phase for e in evs if e.state == State.WAITING] == [
        Phase.LOCKED,
        Phase.LOCKED,
    ]
    assert evs[-1].state == State.SUCCESS


async def test_check_not_trusted_stops():
    evs = await collect(DevModeWizard(Script(detect=[NotTrusted("x")]), FAST).check())
    assert evs[-1].state == State.NOT_TRUSTED


async def test_check_no_device_shown_once_then_recovers():
    b = Script(detect=[NoDevice(), NoDevice(), dev()], status=[False])
    evs = await collect(DevModeWizard(b, FAST).check())
    assert [e.state for e in evs].count(State.NO_DEVICE) == 1
    assert evs[-1].state == State.READY


async def test_check_no_usbmuxd():
    b = Script(detect=[NoUsbmuxd(), dev()], status=[True])
    evs = await collect(DevModeWizard(b, FAST).check())
    assert evs[1].state == State.NO_USBMUXD and evs[-1].state == State.SUCCESS


async def test_activate_full_reboot_flow():
    b = Script(
        present=[True, True, False, False, True, True, True],
        status=[False, False, False, True],  # settings, (reboot), confirm, ok
    )
    evs = await collect(DevModeWizard(b, FAST).activate())
    phases = [e.phase for e in evs if e.state == State.WAITING]
    assert phases == [Phase.SETTINGS, Phase.REBOOTING, Phase.CONFIRM]
    assert evs[-1].state == State.SUCCESS
    assert "accept" in b.calls


async def test_activate_passcode_set_falls_back_to_settings():
    b = Script(enable=[PasscodeSet("x")], status=[True])
    evs = await collect(DevModeWizard(b, FAST).activate())
    assert any("passcode" in e.detail for e in evs)
    assert evs[-1].state == State.SUCCESS


async def test_activate_enable_disconnect_keeps_watching():
    b = Script(enable=[BackendError("closed")], status=[True])
    evs = await collect(DevModeWizard(b, FAST).activate())
    assert evs[-1].state == State.SUCCESS


async def test_activate_no_device_is_fatal():
    evs = await collect(DevModeWizard(Script(reveal=[NoDevice()]), FAST).activate())
    assert evs[-1].state == State.NO_DEVICE


async def test_watch_timeout():
    t = iter(range(0, 10_000, 100))
    w = DevModeWizard(
        Script(), PollConfig(tick=0, watch_cap=250), clock=lambda: next(t)
    )
    evs = await collect(w.watch())
    assert evs[-1].state == State.ERROR and evs[-1].detail == "watch_timeout"
