# Live JPEG settings

Date: 2026-11-27

The Settings page adds an encoder choice and an integer JPEG quality field to the existing Save action. `decisions::config::apply_config_body` validates both before writing. `routes::config_post` and `save_stream_height` share the configuration write lock because a Fit screen action or resolution tap can overlap a Settings save.

`GET /config` reports both the saved encoder and the active encoder. Hardware availability depends on the runtime and on a real encode in the capture thread, so the page shows pending until a frame is attempted. The user can keep Quick Sync selected through a software fallback.
