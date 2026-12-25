# Recovery and removal

## If a run stops

A reviewed batch has one History run. Analysis and its service charges stay on the earlier analysis run. A conflict found **before** approval is excluded from the ready count, not recorded as an attempted edit. If another route holds the proposed title, dependent names must wait too. A description that mentions a proposed stop needs that stop. You can still approve independent ready fields.

After approval, use **View history** to see verified changes and any skipped or uncertain fields on that exact run. Stop prevents further submissions, not verification of a request already sent. Check unresolved work before retrying. Restoring selected fields does not undo unrelated changes.

History shows AI analysis as **in progress** only while its own job holds a live lease. **Interrupted** means the job ended without a final result. **Status unknown** means Routesmith could not verify the owner. Reopen History before deciding whether to start another run.

A possible request may have incurred a charge even if no response was saved. The total estimate is then unavailable; a partial subtotal covers only known usage. Check your provider’s billing records. Opening History never retries an AI request or authorizes an edit. If local recording fails, correct the storage problem before starting another run. Routesmith preserves the earlier evidence before another paid analysis can start.

After an Update, verified edit, restore or deletion, you can keep working without dismissing a dialog. Choose **Details** for the result or **View history** for that exact run. A later result does not resolve an earlier interrupted request. Use **Open History → Check status** to verify outstanding work.

Quitting or closing the window ends the foreground session immediately. Choose **Stop** to interrupt the displayed job and prevent new sends. An independent daily worker can continue after the window closes. Reopen the same account and inspect History before starting another run.

1. Open History for the correct Komoot account. An interrupted request may already have reached Komoot. Choose **Check status**. It reads the result and never submits the original change again. Refresh and Update preserve ownership of the affected fields until verification finishes.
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

The [profile reopen test](verification.md#desktop-profile-reopen) covers repeated sessions of the same build. Keep the original data intact until a replacement build can read the journal. The 0.x CLI cannot open a desktop profile.

Follow the [release guide](release.md) to verify the checksum signature and the replacement installer. Limit activity to **History → Check status** until outstanding requests are resolved. Check every affected run before deliberately enabling scheduling or deletion again.

## Replace an earlier desktop build

Version 1.0 starts the desktop release series. If an earlier build has a higher version number, Windows and Ubuntu may block an in-place installation.

1. Disable Daily sync and automatic deletion. Let any active work finish and resolve outstanding changes in History.
2. Quit Routesmith and [back up the entire private data directory](#keep-the-recovery-records). Keep this copy until you have checked your library and History.
3. [Verify the new installer](release.md#verify-a-download). On macOS replace the app in Applications. On Windows or Ubuntu remove only the installed app, keep its data, then install the new package. Leave downgrade protections enabled.
4. Check your account, library and History before re-enabling any automation. If anything is missing, keep the backup intact and leave automation off.

## Uninstall

1. In **Settings → Update preferences**, disable Daily sync and confirm that no job or next run is shown. Turn off automatic deletion. If the task is stale, use the app’s repair or removal action. Each OS user with a registration should do this in their own session.
2. Save an organization backup and any GPX exports you want. Check History for unresolved work. Remove optional provider keys and sign out if you want to remove the current session from the vault. If cleanup reports a failure, resolve it before removing the installed app.
3. On macOS quit and remove Routesmith from Applications. On Windows use Installed apps for the current user. The uninstaller checks removal of the owned task before deleting the worker. On Ubuntu remove the `routesmith` package after disabling the user timer.
4. Keep the private data directory until you have accounted for outstanding changes. Removing the app does not undo remote changes or delete Komoot routes. It cannot remove a job owned by another product.

If the UI cannot start, the installed worker can retire its own registration without starting maintenance. Run the matching command as the affected signed-in user, before deleting the app. A nonzero exit means cleanup still needs investigation. If the worker was already removed, restore the same installation location first.

| System | Private cleanup command |
| --- | --- |
| macOS | `/Applications/Routesmith.app/Contents/MacOS/routesmith-worker --unregister` |
| Windows PowerShell, from the installation directory | `.\routesmith-worker.exe --unregister` |
| Ubuntu | `/usr/lib/routesmith/routesmith-worker --unregister` |

The commands do not remove credentials, recovery data or independent scheduled jobs.
