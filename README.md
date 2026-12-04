# NoammProxy (Rust)

Rust rewrite of the Kotlin/Ktor NoammProxy Minecraft proxy. Listens on `25565`,
answers server-list pings with a custom MOTD

Reads `files/proxy.json` and `files/server.png` from the working directory

## Run with Docker

from the folder that holds `files/`:

```bash
docker run -d --name noamm-proxy --restart unless-stopped --network host -v "${PWD}/files:/files" ghcr.io/noamm-dev/noamm-proxy:latest
```

## Config

Both files are read once at startup, so restart the proxy after editing them.
A missing file or broken JSON crashes it on boot with the file name in the error.

### `proxy.json`

```json
{
  "server": "mc.hypixel.net", // server ip to connect. (follows its _minecraft._tcp SRV record like the client, else port 25565; version and protocol on serverlist are taken from it)
  "desc": "§bNoamm's Proxy. 26.1.2", // description in the motd of the proxy on serverlist
  "maxPlayers": 67, // max players to show in the serverlist
  "onlinePlayers": 69, // online players count to show in the serverlist
  "whitelist": ["Noamm", "NoammALT"] // list of minecraft igns that are allowed to use the proxy
}
```
All keys are required.

### `server.png`
Server list icon, sent as-is. Use a 64x64 PNG.