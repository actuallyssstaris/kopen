# kopen

Your own Kobo sync server. Point the reader at it and your books show up like store books.

Built for the Kobo Clara Colour. Other Kobos may work.

## Run

```yaml
services:
  kopen:
    image: ghcr.io/actuallyssstaris/kopen:latest
    restart: unless-stopped
    ports: ["3000:3000"]
    environment:
      PUBLIC_URL: http://192.168.1.10:3000
      API_KEY: pick-a-secret
    volumes:
      - ./books:/library:ro
      - ./data:/app/data
```

On the Kobo, in `.kobo/Kobo/Kobo eReader.conf`:

```ini
[OneStoreServices]
api_endpoint=http://192.168.1.10:3000/pick-a-secret/kobo
```

Press Sync.

## Works

- Books, covers, series
- Downloads
- Reading position
- Read in the browser

## Next

- Store tab shows your own books (search, lists, book pages)
- Kobo purchases still sync
- Web store at `/store`: shelves, search, book pages, ratings and reviews
- Switch servers from a NickelMenu entry
- Bookmarks and highlights
- Collections

## Thanks

Fork of [kobink](https://github.com/tswh0/kobink), itself a fork of [potatoeggy/kobink](https://github.com/potatoeggy/kobink).

AGPL-3.0
