#!/usr/bin/env python3
"""The browser client's way to the game server: a page can open no TCP or UDP socket, so each of its sockets is a
WebSocket here, /play/net/tcp/PORT or /play/net/udp/PORT, passed on to that port of the server. It reads nothing of
what it passes: the log-in stays encrypted between the player and the server.

    web/bridge.py SETTINGS.json

    {"listen": ["127.0.0.1", 3110],          where the web server sends /play/net/
     "origins": ["https://ffxi.online"],     the pages allowed to connect
     "tcp": {"54231": "10.0.8.20"},          each port's machine ("54230-54231" for a run of them)
     "udp": {"54300-54600": "10.0.8.21"},
     "say_who": ["54230-54231"],             TCP ports that are told the player's address first (PROXY protocol 1);
                                             only for servers that expect it (login.TRUSTED_PROXY)
     "per_player": 24, "total": 2000}        open sockets at most
"""
import asyncio, base64, hashlib, json, sys, time

GUID = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
BIG = 1 << 20
IDLE = 300
# A browser answers each ping by itself, so a quiet connection of a page still open never reaches IDLE: somebody can
# take their time over a new character.
PING = 60


def ports(table):
    out = {}
    for k, host in table.items():
        a, _, b = k.partition("-")
        for p in range(int(a), int(b or a) + 1):
            out[p] = host
    return out


class Bridge:
    def __init__(self, conf):
        self.conf = conf
        self.to = {"tcp": ports(conf["tcp"]), "udp": ports(conf["udp"])}
        self.say_who = ports(dict.fromkeys(conf.get("say_who", [])))
        self.open = {}

    async def client(self, r, w):
        who = None
        try:
            head = (await asyncio.wait_for(r.readuntil(b"\r\n\r\n"), 10)).decode("latin-1").split("\r\n")
            fields = {k.strip().lower(): v.strip() for k, _, v in (x.partition(":") for x in head[1:])}
            path = head[0].split(" ")[1].split("?")[0].strip("/").split("/")
            answer = self.refuse(path, fields)
            who = fields.get("x-forwarded-for", "").split(",")[-1].strip() or str(w.get_extra_info("peername")[0])
            if not answer and (self.open.get(who, 0) >= self.conf.get("per_player", 24)
                               or sum(self.open.values()) >= self.conf.get("total", 2000)):
                answer = "429 Too Many Requests"
            if answer:
                who = None
                w.write(f"HTTP/1.1 {answer}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".encode())
                await w.drain()
                return
            self.open[who] = self.open.get(who, 0) + 1
            key = base64.b64encode(hashlib.sha1(fields["sec-websocket-key"].encode() + GUID).digest()).decode()
            w.write(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                     f"Sec-WebSocket-Accept: {key}\r\n\r\n").encode())
            kind, port = path[2], int(path[3])
            host = self.to[kind][port]
            await (self.tcp(r, w, host, port, who) if kind == "tcp" else self.udp(r, w, host, port))
        except (OSError, asyncio.TimeoutError, asyncio.IncompleteReadError, asyncio.LimitOverrunError, ValueError, IndexError):
            pass
        finally:
            if who:
                self.open[who] -= 1
                if not self.open[who]:
                    del self.open[who]
            w.close()

    def refuse(self, path, fields):
        if "sec-websocket-key" not in fields:
            return "400 Bad Request"
        if fields.get("origin") not in self.conf["origins"]:
            return "403 Forbidden"
        if len(path) != 4 or path[2] not in self.to or not path[3].isdigit() or int(path[3]) not in self.to[path[2]]:
            return "404 Not Found"

    async def tcp(self, r, w, host, port, who):
        try:
            sr, sw = await asyncio.wait_for(asyncio.open_connection(host, port), 10)
        except (OSError, asyncio.TimeoutError):
            w.write(frame(8, b""))
            return
        if port in self.say_who:
            sw.write(f"PROXY {'TCP6' if ':' in who else 'TCP4'} {who} {host} 0 {port}\r\n".encode())
        w.write(frame(1, b""))

        async def back():
            while b := await sr.read(65536):
                w.write(frame(2, b))
                await w.drain()
            w.write(frame(8, b""))
            await w.drain()

        async def out():
            async for m in messages(r, w):
                sw.write(m)
                await sw.drain()

        try:
            await first(back(), out(), pings(w))
        finally:
            sw.close()

    async def udp(self, r, w, host, port):
        class Back(asyncio.DatagramProtocol):
            def datagram_received(self, b, _):
                # A player too slow to take them loses them, as on any network.
                if w.transport.get_write_buffer_size() < BIG:
                    w.write(frame(2, b))

        t, _ = await asyncio.get_running_loop().create_datagram_endpoint(Back, remote_addr=(host, port))
        w.write(frame(1, b""))
        try:
            async for m in messages(r, w):
                t.sendto(m)
        finally:
            t.close()


async def pings(w):
    while True:
        await asyncio.sleep(PING)
        w.write(frame(9, b""))
        await w.drain()


async def first(*work):
    tasks = [asyncio.ensure_future(x) for x in work]
    try:
        done, _ = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
        for d in done:
            d.result()
    finally:
        for t in tasks:
            t.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)


def frame(op, b):
    n = len(b)
    size = bytes([n]) if n < 126 else b"\x7e" + n.to_bytes(2, "big") if n < 65536 else b"\x7f" + n.to_bytes(8, "big")
    return bytes([0x80 | op]) + size + b


async def messages(r, w):
    """The player's messages, until the player closes or stays silent for IDLE seconds."""
    whole = b""
    while True:
        a, b = await asyncio.wait_for(r.readexactly(2), IDLE)
        n = b & 127
        if n > 125:
            n = int.from_bytes(await r.readexactly(2 if n == 126 else 8), "big")
        if not b & 128 or n + len(whole) > BIG:
            return
        mask = await r.readexactly(4)
        data = await r.readexactly(n)
        data = (int.from_bytes(data, "big") ^ int.from_bytes((mask * (n // 4 + 1))[:n], "big")).to_bytes(n, "big")
        op = a & 15
        if op == 8:
            return
        if op == 9:
            w.write(frame(10, data))
        elif op < 3:
            whole += data
            if a & 128:
                yield whole
                whole = b""


async def main():
    conf = json.load(open(sys.argv[1]))
    server = await asyncio.start_server(Bridge(conf).client, *conf["listen"])
    print(time.strftime("%F %T"), "listening on", *conf["listen"], flush=True)
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    asyncio.run(main())
