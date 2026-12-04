# rprox

Minecraft proxy that lets you connect to a server with a diff ip address and to get better ping because fuck exitlag. 

Reads `files/proxy.json` and `files/server.png` from the working directory

## Run with Docker

from the folder that holds `files/`:

```bash
docker run -d --name rprox --restart unless-stopped -p 25565:25565 -v "${PWD}/files:/files" ghcr.io/noamm-dev/rprox:latest
```

## Config

Both files are read once at startup, so restart the proxy after editing them.
A missing file or broken JSON crashes it on boot with the file name in the error.

### `proxy.json` All are required

```json
{
  "server": "mc.hypixel.net", // server ip to connect
  "desc": "§bNoamm's Proxy.", // the motd on serverlist
  "maxPlayers": 2, // max players connected through the proxy at once.
  "whitelist": ["Noamm", "NoammALT"] // igns that can use the proxy, empty allows everyone
}
```

### `server.png`
Server icon. like a 64x64 image.