"""L'altra metà delle prove di Sendspin: la libreria di riferimento (`pip install aiosendspin av numpy pillow`).

  sendspin.py speaker code|token|open   una cassa; dice il codice, conta il suono che arriva
  sendspin.py server code|token         un server come Music Assistant; il codice lo legge da stdin

Racconta quello che succede con un JSON per riga.
"""
import asyncio
import base64
import json
import secrets
import sys

from aiosendspin.client import ClientListener, SendspinClient
from aiosendspin.client.models import PairingSupport
from aiosendspin.models.player import ClientHelloPlayerSupport, SupportedAudioFormat
from aiosendspin.models.types import AudioCodec, MediaCommand, PairingCodeFormat, PairMethod, PlayerCommand, Roles, SignalState
from aiosendspin.noise.keys import Identity, psk_id_for
from aiosendspin.noise.pairing import PairingAttempt
from aiosendspin.noise.pairing_token import PSKPairingToken, decode_psk_token, encode_psk_token
from aiosendspin.noise.trust_store import InMemoryClientPairingStore, InMemoryServerPairingStore, PairingPsk


def say(**what):
    print(json.dumps(what, default=str), flush=True)


async def line():
    text = await asyncio.get_running_loop().run_in_executor(None, sys.stdin.readline)
    return text.strip()


async def speaker(how):
    identity, store = Identity.generate(), InMemoryClientPairingStore()

    async def show(code, *, grouped):
        if code:
            say(code=code)

    support = PairingSupport(pairing_code_display=show) if how == "code" else None
    if how == "token":
        psk = secrets.token_bytes(32)
        await store.set_pairing_psk(PairingPsk(psk_id_for(psk), psk))
        say(token=encode_psk_token(PSKPairingToken(client_id=identity.peer_id, pairing_psk=psk)))
    formats = [SupportedAudioFormat(AudioCodec.FLAC, 2, 48000, 16), SupportedAudioFormat(AudioCodec.PCM, 2, 48000, 16)]
    commands = [PlayerCommand.VOLUME, PlayerCommand.MUTE]

    async def connection(ws):
        client = SendspinClient(
            identity, "Cassa di prova", [Roles.PLAYER, Roles.METADATA, Roles.CONTROLLER], pairing_store=store,
            player_support=ClientHelloPlayerSupport(formats, 400_000), state_supported_commands=commands,
            initial_volume=40, pairing_support=support,
        )
        if how == "code":
            client.open_pairing_window()
        if how == "open":
            await client.set_unpaired_access(enabled=True)
        ended = asyncio.Event()

        def started(message):
            header = message.payload.player.codec_header
            say(start=message.payload.player.codec, header=header)

        def command(payload):
            p = payload.player
            if p and p.volume is not None:
                say(volume=p.volume)
                asyncio.ensure_future(client.send_player_state(available=True, volume=p.volume, muted=False))

        client.add_stream_start_listener(started)
        client.add_stream_end_listener(lambda roles: say(end=roles))
        client.add_stream_clear_listener(lambda message: say(clear=True))
        client.add_server_command_listener(command)
        client.add_metadata_listener(lambda s: s and s.metadata and say(title=s.metadata.title, progress=str(s.metadata.progress)))
        client.add_audio_chunk_listener(
            lambda at, data, *rest: say(at=at, ahead=client.compute_play_time(at) - client.now_us(), data=base64.b64encode(data).decode())
        )
        client.add_disconnect_listener(ended.set)
        async def orders():
            while order := await line():
                say(order=order)
                await client.send_group_command(MediaCommand(order))

        reading = asyncio.ensure_future(orders())
        say(connected=True)
        await client.attach_websocket(ws)
        await ended.wait()
        reading.cancel()
        say(gone=True)

    listener = ClientListener(identity.peer_id, connection, port=int(sys.argv[3]), host="127.0.0.1", advertise_mdns=False)
    await listener.start()
    say(ready=True)
    await asyncio.Event().wait()


async def server(how):
    from aiosendspin.server import SendspinServer
    from aiosendspin.server.roles.source.events import SourceSignalChangedEvent, SourceStreamEndedEvent, SourceStreamStartedEvent
    from aiosendspin.server.server import ClientAddedEvent, ClientConnectedEvent

    host = SendspinServer(asyncio.get_running_loop(), Identity.generate(), "Casa di prova", pairing_store=InMemoryServerPairingStore())
    seen = set()

    async def listen(handle):
        import numpy
        count, loud = 0, 0
        async for pcm, at in handle:
            count += 1
            loud = max(loud, int(numpy.abs(numpy.frombuffer(pcm, dtype=numpy.int16).astype(int)).max()))
            if count % 25 == 0:
                say(heard=count, loud=loud, late=host.clock.now_us() - at)
                loud = 0

    def on_client(client, event):
        if isinstance(event, SourceSignalChangedEvent):
            say(signal=str(event.signal.value))
            if event.signal is SignalState.PRESENT:
                client.role("source@v1").request_start()
        elif isinstance(event, SourceStreamStartedEvent):
            say(stream=str(event.audio_format))
            asyncio.ensure_future(listen(event.handle))
        elif isinstance(event, SourceStreamEndedEvent):
            say(stream_end=True)

    async def pair(client_id):
        try:
            if how == "token":
                token = decode_psk_token(await line())
                attempt = PairingAttempt(PairMethod.PAIRING_PSK, pairing_psk=token.pairing_psk, client_id=token.client_id)
            else:
                attempt = PairingAttempt(PairMethod.DYNAMIC_PAIRING_CODE, pairing_code_provider=line, pairing_format=PairingCodeFormat.DIGITS)
            await host.initiate_pairing(client_id, attempt)
            say(paired=True)
        except Exception as e:
            say(error=repr(e))

    def on_server(_, event):
        say(event=type(event).__name__)
        client = host.get_client(getattr(event, "client_id", "")) if hasattr(event, "client_id") else None
        if client and client.client_id not in seen:
            seen.add(client.client_id)
            client.add_event_listener(on_client)
            asyncio.ensure_future(pair(client.client_id))

    host.add_event_listener(on_server)
    await host.start_server(port=int(sys.argv[3]), host="127.0.0.1", discover_clients=False, advertise_addresses=[])
    say(ready=True)
    await asyncio.Event().wait()


if __name__ == "__main__":
    if "-v" in sys.argv:
        import logging
        logging.basicConfig(level=logging.DEBUG, stream=sys.stderr)
    asyncio.run({"speaker": speaker, "server": server}[sys.argv[1]](sys.argv[2]))
