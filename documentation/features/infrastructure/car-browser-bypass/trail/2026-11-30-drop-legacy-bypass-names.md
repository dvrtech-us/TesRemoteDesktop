# Drop the old bypass flag and nftables cleanup

- Date: 2026-11-30
- Feature: car-browser-bypass
- Related code: `tesremotedesktop/src/serve.rs`, `tesremotedesktop/src/decisions/bypass.rs`, `tesremotedesktop/src/linux.rs`

## Context

The bypass still accepted the previous flag name and, after a successful nftables script, deleted a table created by the previous product. That laptop is the only install that had the old table.

## Decisions

`--no-bypass` is the only flag that skips the `100.64.0.1` address and the forward rules. `linux::start_bypass` runs `ip addr add` and one `nft -f` of the `ip tesremotedesktop` script. It does not run a second `nft` command. `TESREMOTE_BYPASS_IFACE` is the only interface setting.

## Alternatives Considered

- Keep the old flag as a hidden alias: rejected. The flag string is the old product name, and nothing in this tree starts the server with it.
- Keep deleting the old nftables table: rejected. A missing table was already ignored, and a new install never creates it.

## Consequences

- Positive: the bypass path names only `tesremotedesktop`.
- Negative: a host that still has the old table keeps those rules until the operator deletes the table.
