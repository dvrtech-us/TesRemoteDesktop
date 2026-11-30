# Drop the previous settings prefix

- Date: 2026-11-30
- Feature: configuration
- Related code: `tesremotedesktop/src/decisions/settings.rs`, `tesremotedesktop/src/settings.rs`, `tesremotedesktop/src/decisions/config.rs`

## Context

The only machine that still had files from the previous product name was one laptop. Reading a second prefix, and deleting that prefix's lines on save, was compatibility for an install this build no longer supports.

## Decisions

`resolve_setting` takes three values: a runtime write, the real `TESREMOTE_<NAME>` variable, then `.env` `TESREMOTE_<NAME>`. A blank or whitespace-only value is unset. `POST /config` writes `TESREMOTE_` lines through `rewrite_env` and leaves every other line, including unknown keys, in place. A blank `cfToken` is not written, so a stored `TESREMOTE_CF_TOKEN` line stays. Setting keys from `.env` are still not copied into the process environment.

## Alternatives Considered

- Keep reading the old prefix when `TESREMOTE_` is unset: rejected. It kept the old product name in the server and in every settings test.
- Delete unknown lines that look like the old prefix: rejected. A save now treats any non-`TESREMOTE_` line as an unknown line and keeps it.

## Consequences

- Positive: one prefix, and a save cannot drop a line it does not understand.
- Negative: an `.env` that only has the old prefix is unread. The operator copies the values onto `TESREMOTE_` keys.
