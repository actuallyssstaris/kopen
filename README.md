# kOpen

Your own Kobo server. Your books sync to the reader like store books, your
family gets their own shelves, and your libraries lend through it.

- **Sync** — books, covers, series, collections, reading position, all over Kobo's own sync
- **kOpen Store** — a web app for your library, on the Kobo and in any browser
- **openDrive** — borrow from libraries: lend your own books, browse OPDS catalogs and the Internet Archive, link out to OverDrive libraries
- **Accounts** — invites, roles, two-step sign-in, OpenID Connect and GitHub, quotas
- **WayPoint** — switch the Kobo between kOpen and Kobo's servers from a menu

## Run

```yaml
services:
  kopen:
    image: ghcr.io/actuallyssstaris/kopen:latest
    restart: unless-stopped
    ports: ["80:3000"]
    environment:
      PUBLIC_URL: http://192.168.1.10
      API_KEY: pick-a-secret
    volumes:
      - ./books:/library
      - ./data:/app/data
```

```sh
docker compose up -d
```

Open `http://192.168.1.10`, sign in as `admin` with your `API_KEY`, and choose a new password.

## Connect a Kobo

Plug the Kobo in and edit `.kobo/Kobo/Kobo eReader.conf`:

```ini
[OneStoreServices]
api_endpoint=http://192.168.1.10/<your sync key>/kobo
```

Your sync key is on the **Account** page. Eject and press Sync.

## Settings

| Variable | Default | |
|---|---|---|
| `PUBLIC_URL` | — | Address the Kobo and browsers use |
| `API_KEY` | — | First admin password |
| `LIBRARY_PATH` | `/library` | Your books |
| `DATA_DIR` | `/app/data` | Accounts, loans, covers, settings |
| `TRUST_PROXY` | off | `1` behind a reverse proxy |
| `SMTP_HOST` `SMTP_PORT` `SMTP_USER` `SMTP_PASSWORD` `SMTP_FROM` `SMTP_SECURITY` | — | Mail for invites and password resets |
| `OIDC_ISSUER` `OIDC_CLIENT_ID` `OIDC_CLIENT_SECRET` | — | Sign in with your identity provider |
| `GITHUB_CLIENT_ID` `GITHUB_CLIENT_SECRET` | — | Sign in with GitHub |
| `OVERDRIVE_CLIENT_KEY` `OVERDRIVE_CLIENT_SECRET` | — | Search OverDrive catalogs in kOpen |
| `LIBRARY_TRASH` | `on` | `off` deletes books outright |
| `RATE_LIMIT` | `on` | `off` turns request limits off |

More: [hosting](docs/hosting.md) · [openDrive](docs/opendrive.md) · [backups](docs/backups.md)

## Legal

kOpen never removes DRM. Library loans arrive exactly as the library issues them.

## Thanks

Built on [kobink](https://github.com/tswh0/kobink) and [potatoeggy/kobink](https://github.com/potatoeggy/kobink).

AGPL-3.0
