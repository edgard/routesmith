# Recovery and removal

## If a run stops

1. Open History for the correct Komoot account. An interrupted request may already have reached Komoot. Choose **Check status**. It reads the result and never submits the original change again. Refresh and Analyze preserve ownership of the affected fields until verification finishes.
2. If verification is inconclusive, leave that run unresolved. Check your connection, reconnect the same account if needed, and check again. A timeout alone cannot show whether a save happened. Avoid another client editing that ride until you know the result.
3. Use **Resume** only for the remaining approved restore operations you still want. Check any archived rides named in the preview. **End remaining work** releases unissued work after outstanding requests are accounted for. It leaves verified changes in place. Run details retain the reasons for any fields skipped at preview, even after a restart. A skipped field needs a new review before another restore.
4. To undo another field, open the original run and approve that field separately. Recoverable edits require a matching current state. Permanent deletions cannot be undone. Resolved records and deletion checkpoints expire after 365 days. Unresolved evidence and active protections survive retention.

If Komoot explicitly rejects a request, Routesmith records the rejection before checking the route. An independent read must confirm the original state. A matching edit by another client cannot turn a rejection into a success. After a partial restore, further changes to route details can block the next step even when the map and title look unchanged.

For a duplicate removal, Routesmith verifies the surviving route against the evidence it saved before sending the request. If the route's metadata changed or the checkpoint is missing, the result stays unresolved even when the older copy is gone. Preserve the journal and avoid repeating the deletion.

## Keep the recovery records

Settings shows the effective locations. Quit the window and stop the worker before copying files. Preserve the entire private data directory together with its database sidecars. Keep the copy private and encrypted. An organization backup alone cannot restore the journal.

| System | Private data | Rebuildable downloads |
| --- | --- | --- |
| macOS | `~/Library/Application Support/Routesmith Desktop` | `~/Library/Caches/Routesmith Desktop` |
| Windows | `%LOCALAPPDATA%\Routesmith Desktop\Data` | `%LOCALAPPDATA%\Routesmith Desktop\Cache` |
| Linux | `$XDG_STATE_HOME/routesmith-desktop` or `~/.local/state/routesmith-desktop` | `$XDG_CACHE_HOME/routesmith-desktop` or `~/.cache/routesmith-desktop` |

If the journal is missing or damaged, suspend scheduling and leave remote edits disabled. Preserve the current directory and investigate with a complete, known-good backup for that account. Replacing it with an empty database or an older checkpoint could hide an issued request. Never paste database contents, private tracks, keys or session logs into a public issue.

## If a build fails

Stop distributing the affected installer. Turn off automatic deletion and disable Daily sync. Stop foreground work safely and allow issued requests to finish verification. Preserve all private data before changing binaries.

Routesmith 3.0.0-rc.1 is the first desktop release candidate. The [profile reopen test](verification.md#desktop-profile-reopen) covers repeated sessions of the same build. Upgrading or downgrading between desktop binaries remains unverified. Keep the original data intact until a replacement build can read the journal.

Follow the [release guide](release.md) to verify the checksum signature and the replacement installer. On macOS, the candidate requires version 14.0 or later. Limit activity to **History → Check status** until outstanding requests are resolved. Check every affected run before deliberately enabling scheduling or deletion again.

## Uninstall

1. In **Settings → Automation**, disable Daily sync and confirm that no job or next run is shown. Turn off automatic deletion. If the task is stale, use the app’s repair or removal action. Each OS user with a registration should do this in their own session.
2. Save an organization backup and any GPX exports you want. Check History for unresolved work. Remove optional provider keys and sign out if you want to remove the current session from the vault. If cleanup reports a failure, resolve it before removing the installed app.
3. On macOS quit and remove Routesmith from Applications. On Windows use Installed apps for the current user. The uninstaller checks removal of the owned task before deleting the worker. On Ubuntu remove the `routesmith` package after disabling the user timer.
4. Keep the private data directory until you have accounted for outstanding changes. Removing the app does not undo remote changes or delete Komoot routes. It cannot remove a job owned by another product.

If the UI cannot start, the installed worker can retire its own registration without starting maintenance. Run the matching command as the affected signed-in user, before deleting the app. A nonzero exit means cleanup still needs investigation. If the worker was already removed, restore the same installation location first.

| System | Private cleanup command |
| --- | --- |
| macOS | `/Applications/Routesmith.app/Contents/MacOS/routesmith-worker --unregister` |
| Windows PowerShell, from the installation directory | `.\routesmith-worker.exe --unregister` |
| Ubuntu | `/usr/bin/routesmith-worker --unregister` |

The commands do not remove credentials, recovery data or independent scheduled jobs.
