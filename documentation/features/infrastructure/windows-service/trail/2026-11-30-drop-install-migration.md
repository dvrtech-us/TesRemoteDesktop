# Drop install migration

- Date: 2026-11-30
- Feature: windows-service
- Related code: `tesremotedesktop/src/win_service.rs`, `tesremotedesktop/src/linux.rs`, `tesremotedesktop/src/decisions/service.rs`, `tesremotedesktop/src/paths.rs`

## Context

`service install` stopped another service, waited until its process was gone, copied `.env`, the certificate, the key, the ACME account, and the database, then deleted that service. On Linux it copied the same files and printed a disable command for the old unit. The only machine that had that install was one laptop.

## Decisions

Windows `service install` opens the Service Control Manager, creates or updates `TesRemoteDesktop`, sets the description and the restart-after-5-second failure actions, prints the `sc start` hint, and warns about scheduled tasks. It does not start the service, copy files, or open any other service. The warning matches `tesremotedesktop.exe` (`SERVER_EXE_NAME`) in the "Task To Run" column only. Linux `service install` writes `/etc/systemd/system/tesremotedesktop.service`, runs `systemctl daemon-reload`, and enables the unit. `service uninstall` still removes only `TesRemoteDesktop`.

`src/migrate.rs`, `src/decisions/migrate.rs`, and `src/decisions/legacy.rs` are gone. `paths.rs` no longer names another data directory.

## Alternatives Considered

- Leave the copy in place and stop naming the old service: rejected. The copy existed only to move that one laptop's files, and the names would still be in the binary.
- Keep warning about a task that launches the old executable: rejected. That executable is not this build, and a task that launches `tesremotedesktop.exe` is what holds ports 8080 and 8443.

## Consequences

- Positive: install registers this service and nothing else.
- Negative: files left in another program-data folder are not copied. The operator places `.env`, the certificate, the key, the ACME account, and `tesremotedesktop.db` in `%ProgramData%\TesRemoteDesktop` (Windows) or the XDG config and data directories (Linux).
