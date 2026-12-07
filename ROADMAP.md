# Roadmap

## Done
- Kobo sync for your own library, merged with Kobo purchases
- kOpen Store on the Kobo, built from your library
- Ratings and reviews (Kobo and web)
- DRM detection: DRM books sync to the Kobo, web reader skips them
- kOpen Store web app: home, library, series, authors, stats, account, upload, dark mode
- Collections, synced with the Kobo
- WayPoint server switcher (NickelMenu, on-device)
- Default port 80

## Now: accounts
- [ ] Users and roles (admin, member), Argon2id passwords
- [ ] Invites, first-run admin setup, migration of the current key
- [ ] Sessions with revoke, login throttling, origin checks
- [ ] Two-step sign-in (TOTP)
- [ ] Sign in with OpenID Connect and GitHub, optional
- [ ] Per-user sync address, progress, reviews, collections

## Next: openDrive
- [ ] Library cards
- [ ] Copies per title, loans with due dates, renew, return early
- [ ] Holds queue with notice and pickup window
- [ ] Patron limits, lending history
- [ ] Loans appear and expire on the Kobo through sync
- [ ] Admin: loan rules, patrons, circulation stats

## Then: open libraries
- [ ] Project Gutenberg catalog, streamed from source
- [ ] Internet Archive open books, streamed from source

## Also
- [ ] Wishlist
- [ ] Devices page
- [ ] Highlights and notes
- [ ] Reading time from the Kobo in stats
- [ ] Better web reader (foliate-js)
- [ ] Autostart and stable IP on the server
- [ ] WayPoint tested on device

## Last
- [ ] README and docs
- [ ] Release
