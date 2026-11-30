# Configuration — Behavior Baseline

- `GET /config` contains `httpsHost`, `acmeEmail`, `videoRoot`, `logLevel`, `streamHeight`, `jpegEncoder`, `jpegQuality`, `activeJpegEncoder`, `jpegEncoderFallback`, `quickSyncSupported`, `inputMode`, `version`, `cfTokenSet` and does not contain the Cloudflare token.
- A setting is the first non-blank of: a runtime write, real `TESREMOTE_<NAME>`, `.env` `TESREMOTE_<NAME>`.
- A blank `cfToken` keeps the stored `TESREMOTE_CF_TOKEN` line.
- Saving a setting writes `TESREMOTE_<NAME>` and leaves every other line in place.
- Unknown env lines and comments are preserved.
- `restartNeeded` is true only when host, token, or email was written.
- Settings Save never sends `streamHeight`, sends only changed fields, and is disabled until `GET /config` has loaded.
- Stream height outside `240`–`2160` is not saved.
- Input mode is stored only for `touch` or `mouse`.
- Default video root is `C:\video\` on Windows when the key is unset.
- Default log level is `info`. Default input mode is `touch`. Default stream height is `1080`.
- The live JPEG encoder preference defaults to `software` and JPEG quality defaults to `60`. Encoder and quality changes apply on Save without a server restart.
- An encoder value other than `software` or `quicksync`, or a quality outside integer `1`–`100`, rejects the entire Settings POST. Invalid startup values use the defaults.
- The saved encoder preference and quality persist through fallback. Software remains available on Windows and Linux.
