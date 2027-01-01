"""Offline release checks. No GitHub writes, credentials or signing required."""

from contextlib import chdir, redirect_stdout
from functools import partial
from hashlib import sha256
from io import BytesIO
import json
import os
import re
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import release

SHA = 'a' * 40


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        work = self.enterContext(tempfile.TemporaryDirectory())
        self.enterContext(chdir(work))
        self.enterContext(patch.dict(os.environ, GITHUB_REPOSITORY=release.REPO,
                                     GITHUB_REF=release.REF, GITHUB_EVENT_NAME='workflow_dispatch',
                                     GITHUB_OUTPUT='output', GITHUB_SHA=SHA, GITHUB_RUN_ID='42', VERSION='1.0.0',
                                     GITHUB_STEP_SUMMARY='summary', CARGO_NET_OFFLINE='true'))
        self.api = self.enterContext(patch.object(release, 'api', return_value=b'[[]]'))


class Preflight(ReleaseTest):
    def workspace(self, version):
        Path('src').mkdir(exist_ok=True)
        Path('src/lib.rs').touch()
        Path('Cargo.toml').write_text(f'''[workspace.package]
version = "{version}"
[package]
name = "fixture"
version.workspace = true
edition = "2021"
''')
        notes = Path(f'docs/releases/v{version}.md')
        notes.parent.mkdir(parents=True, exist_ok=True)
        notes.write_text('Notes')
        return notes

    def test_stable_and_rc(self):
        for version in ('1.2.3', '1.2.3-rc.4'):
            self.workspace(version)
            subprocess.run(['cargo', 'generate-lockfile'], check=True)
            release.preflight()
            self.assertEqual(Path('output').read_text(), f'version={version}\n')
            Path('output').unlink()

    def test_lockfile_required_and_never_rewritten(self):
        self.workspace('1.0.0')
        with self.assertRaisesRegex(ValueError, 'Cargo.lock'):
            release.preflight()
        subprocess.run(['cargo', 'generate-lockfile'], check=True)
        original = Path('Cargo.lock').read_bytes()
        self.workspace('2.0.0')
        with patch('release.subprocess.run', partial(subprocess.run, stderr=subprocess.PIPE)):
            with self.assertRaises(subprocess.CalledProcessError) as error:
                release.preflight()
        self.assertIn(b'--locked', error.exception.stderr)
        self.assertEqual(original, Path('Cargo.lock').read_bytes())
        self.assertFalse(Path('output').exists())

    def test_source_version_and_notes(self):
        for key in ('GITHUB_REF', 'GITHUB_REPOSITORY', 'GITHUB_EVENT_NAME'):
            with patch.dict(os.environ, {key: 'wrong'}), self.assertRaisesRegex(ValueError, 'master'):
                release.preflight()
        self.workspace('1.0.0-dev')
        with self.assertRaisesRegex(ValueError, 'version'):
            release.preflight()
        notes = self.workspace('1.0.0')
        notes.write_text('  \n')
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, 'notes|docs/releases'):
                release.preflight()
            notes.unlink(missing_ok=True)
        self.api.assert_not_called()

    def test_conflicts_and_api_failure(self):
        self.workspace('1.0.0')
        Path('Cargo.lock').touch()
        for pages in ([b'[[{"name":"v1.0.0"}]]'], [b'[[]]', b'[[{"tag_name":"v1.0.0"}]]']):
            self.api.side_effect = pages
            with self.assertRaisesRegex(ValueError, 'already exists'):
                release.preflight()
        self.api.side_effect = subprocess.CalledProcessError(1, 'gh')
        with self.assertRaises(subprocess.CalledProcessError):
            release.preflight()
        self.assertFalse(Path('output').exists())


class Draft(ReleaseTest):
    def test_create_pins_source_and_never_publishes(self):
        for tag in ('v1.0.0', 'v1.0.0-rc.2'):
            self.api.side_effect = [b'[Guide](../guide.md)', b'[[]]', b'[[]]', b'{"id":7}']
            self.assertEqual(release.create_draft(tag)['id'], 7)
            self.assertIn(f'?ref={SHA}', self.api.call_args_list[-4].args[0])
            self.assertEqual(self.api.call_args.args, ('releases', '-X', 'POST', '--input', '-'))
            metadata = json.loads(self.api.call_args.kwargs['input'])
            self.assertEqual(metadata['target_commitish'], SHA)
            self.assertEqual(metadata['tag_name'], tag)
            self.assertEqual(metadata['prerelease'], '-rc.' in tag)
            self.assertIn(f'/blob/{SHA}/docs/guide.md', metadata['body'])
            self.assertIs(metadata['draft'], True)

    def test_late_conflicts_and_api_errors(self):
        for responses in ([b'[[{"name":"v1.0.0"}]]'], [b'[[]]', b'[[{"tag_name":"v1.0.0"}]]'],
                          [subprocess.CalledProcessError(1, 'gh')]):
            self.api.side_effect = [b'Notes', *responses]
            with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                release.create_draft('v1.0.0')
            self.assertFalse(any(c.args[0] == 'releases' for c in self.api.call_args_list))


class Delivery(ReleaseTest):
    def setUp(self):
        super().setUp()
        self.enterContext(redirect_stdout(None))
        self.files = [Path(name) for name in (*release.TARGETS, 'SHA256SUMS', 'SHA256SUMS.sigstore.json')]
        for path in self.files:
            path.write_bytes(path.name.encode())
        self.metadata = dict(id=19, html_url='https://github.com/draft', tag_name='v1.0.0',
                             draft=True, prerelease=False, target_commitish=SHA,
                             assets=[dict(id=i, name=p.name, state='uploaded') for i, p in enumerate(self.files)])
        dist = Path('dist')
        dist.mkdir()
        packages = [dist / f'Routesmith_1.0.0_{target}' for target in release.TARGETS]
        for package in packages:
            package.write_bytes(b'installer')
        (dist / 'SHA256SUMS').write_text(release.checksums(packages))
        self.enterContext(patch.object(release, 'sign', return_value=self.files))
        self.enterContext(patch.object(release, 'create_draft', return_value=self.metadata))
        self.upload = self.enterContext(patch.object(release, 'upload'))
        self.api.side_effect = self.readback

    def readback(self, endpoint, *args):
        if endpoint.endswith('?per_page=100'):
            return b'[[]]'
        if endpoint == 'releases/19':
            return json.dumps(self.metadata)
        self.assertTrue(endpoint.startswith('releases/assets/'))
        return self.files[int(endpoint.split('/')[-1])].name.encode()

    def test_changed_installer_blocks_draft(self):
        Path('dist/Routesmith_1.0.0_arm64.zip').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'attested'):
            release.draft()
        self.upload.assert_not_called()

    def test_all_assets_verified_by_id(self):
        release.draft()
        self.assertEqual(self.upload.call_count, len(self.files))
        self.assertEqual(self.api.call_count, 3 + len(self.files))  # two lookups, metadata and assets
        summary = Path('summary').read_text()
        for value in (SHA, self.metadata['html_url'], 'v1.0.0'):
            self.assertIn(value, summary)

    def test_no_success_on_incomplete_or_changed_draft(self):
        for change in (dict(target_commitish='master'), dict(draft=False), dict(assets=[]),
                       dict(assets=self.metadata['assets'] * 2)):
            with patch.dict(self.metadata, change), self.assertRaises(ValueError):
                release.draft()
        self.files[0].write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'readback'):
            release.draft()
        self.upload.side_effect = OSError('interrupted')
        with self.assertRaises(OSError):
            release.draft()
        summary = Path('summary').read_text()
        self.assertEqual(summary.count('Do not publish'), 6)
        self.assertEqual(summary.count(self.metadata['html_url']), 6)
        self.assertNotIn('verified draft', summary)


class Signing(ReleaseTest):
    def test_existing_draft_or_failed_lookup_prevents_signing(self):
        for response in (b'[[], [{"tag_name":"v1.0.0", "draft":true}]]',
                         subprocess.CalledProcessError(1, 'gh')):
            self.api.side_effect = [b'[[]]', response]
            with patch.object(release, 'sign') as sign, self.assertRaises((ValueError, subprocess.CalledProcessError)):
                release.draft()
            self.api.assert_called_with('releases?per_page=100', '--paginate', '--slurp')
            sign.assert_not_called()

    def test_manifest_and_signing_errors(self):
        packages = [Path(f'Routesmith_1.0.0_{target}') for target in release.TARGETS]
        for p in packages:
            p.write_bytes(b'installer')
        with patch('release.subprocess.run') as run:
            files = release.sign(packages, Path('.'))
            self.assertEqual(len(files), 5)
            digest = sha256(b'installer').hexdigest()
            self.assertEqual(files[-2].read_text().splitlines(), [f'{digest}  {p.name}' for p in packages])
            verify = run.call_args.args[0]
            self.assertIn(SHA, verify)
            self.assertIn('https://github.com/edgard/routesmith/.github/workflows/release.yml@refs/heads/master', verify)
            self.assertTrue(run.call_args.kwargs['check'])
            for previous in ([], [None]):
                run.side_effect = previous + [subprocess.CalledProcessError(1, 'cosign')]
                with self.assertRaises(subprocess.CalledProcessError):
                    release.sign(packages, Path('.'))


class Artifacts(ReleaseTest):
    def setUp(self):
        super().setUp()
        self.items = {}
        self.blobs = {}
        self.api.side_effect = self.download

    def upload(self, target, version='1.0.0', extra=False):
        buffer = BytesIO()
        number = len(self.blobs) + 1
        with ZipFile(buffer, 'w') as archive:
            archive.writestr(f'Routesmith_{version}_{target}', str(number))
            if extra:
                archive.writestr('extra', 'extra')
        blob = buffer.getvalue()
        self.blobs[f'actions/artifacts/{number}/zip'] = blob
        self.items[target] = dict(id=number, name=f'installer-42-{SHA}-{target}',
                                  workflow_run=dict(id=42, head_sha=SHA), expired=False,
                                  digest='sha256:' + sha256(blob).hexdigest())

    def download(self, endpoint, *args):
        if endpoint == 'actions/runs/42/artifacts?per_page=100':
            return json.dumps([dict(artifacts=list(self.items.values()))])
        return self.blobs[endpoint]

    def test_partial_and_full_retries(self):
        for target in release.TARGETS[1:]:
            self.upload(target)
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, 'arm64.zip'):
                release.collect('1.0.0', Path('.'))
        self.upload('arm64.zip')
        packages = release.collect('1.0.0', Path('.'))
        self.assertEqual([p.read_text() for p in packages], ['3', '1', '2'])
        for target in release.TARGETS:
            self.upload(target)
        packages = release.collect('1.0.0', Path('.'))
        self.assertEqual([p.read_text() for p in packages], ['4', '5', '6'])

    def test_invalid_installer_set(self):
        target = 'arm64.zip'
        for name in release.TARGETS:
            self.upload(name)
        for changes in (dict(expired=True), dict(workflow_run=dict(id=43, head_sha=SHA)),
                        dict(workflow_run=dict(id=42, head_sha='b' * 40)),
                        dict(digest='wrong'), dict(name='other')):
            with self.subTest(changes=changes), patch.dict(self.items[target], changes), \
                    self.assertRaisesRegex(ValueError, target):
                release.collect('1.0.0', Path('.'))
        with patch.dict(self.items, duplicate=self.items[target]), self.assertRaisesRegex(ValueError, target):
            release.collect('1.0.0', Path('.'))
        for options in (dict(extra=True), dict(version='2.0.0')):
            self.upload(target, **options)
            with self.assertRaisesRegex(ValueError, target):
                release.collect('1.0.0', Path('.'))

    def test_failed_or_skipped_replacement_blocks_draft_even_with_old_uploads(self):
        # GitHub Actions, not the artifact listing, knows the matrix result.
        workflow = (Path(__file__).resolve().parents[1] / 'workflows/release.yml').read_text()
        draft = workflow.split('  draft:\n', 1)[1]
        self.assertIn('needs: [preflight, package]', draft)
        self.assertIn("success() && needs.package.result == 'success'", draft)
        self.assertNotIn('continue-on-error', workflow)
        self.assertIn('fail-fast: false', workflow)
        self.assertIn('overwrite: true', workflow)

    def test_release_targets_match_supported_platforms(self):
        workflow = (Path(__file__).resolve().parents[1] / 'workflows/release.yml').read_text()
        expected = ('arm64.zip', 'x64-setup.exe', 'amd64.deb')
        self.assertEqual(release.TARGETS, expected)
        self.assertCountEqual(re.findall(r'target: ([\w.-]+)', workflow), expected)
        for target in expected:
            self.upload(target)
        self.upload('x86_64.zip')
        with self.assertRaisesRegex(ValueError, 'additional release artifact'):
            release.collect('1.0.0', Path('.'))


class PublishedTest(unittest.TestCase):
    def setUp(self):
        self.tag = 'v1.5.0-rc.1'
        self.sha = 'a' * 40
        self.packages = [f'Routesmith_1.5.0-rc.1_{t}' for t in release.TARGETS]
        self.files = {name: name.encode() for name in self.packages}
        self.files['SHA256SUMS'] = ''.join(
            f'{sha256(data).hexdigest()}  {name}\n' for name, data in self.files.items()
        ).encode()
        self.files['SHA256SUMS.sigstore.json'] = b'signature'
        self.metadata = dict(tag_name=self.tag, target_commitish=self.sha, draft=False, immutable=True,
                             prerelease=True, assets=[dict(name=n, state='uploaded') for n in self.files])
        self.verified = []
        api = patch.object(release, 'api', self.read)
        run = patch.object(release.subprocess, 'run', self.command)
        for mock in (api, run):
            mock.start()
            self.addCleanup(mock.stop)

    def read(self, path):
        result = {f'releases/tags/{self.tag}': self.metadata, f'commits/{self.tag}': {'sha': self.sha}}[path]
        return json.dumps(result).encode()

    def command(self, cmd, check):
        self.assertTrue(check)
        if cmd[:4] == ['gh', 'release', 'download', self.tag]:
            for name, data in self.files.items():
                (Path(cmd[cmd.index('--dir') + 1]) / name).write_bytes(data)
        elif cmd[:4] == ['gh', 'release', 'verify-asset', self.tag]:
            self.verified.append(cmd[4].name)
        elif cmd[:3] == ["gh", "attestation", "verify"]:
            self.assertEqual(cmd[cmd.index("--source-digest") + 1], self.sha)
            self.assertIn(f"https://github.com/{release.REPO}/.github/workflows/release.yml@{release.REF}", cmd)
            self.verified.append((cmd[3].name, cmd[-1]))
        else:
            self.assertEqual(cmd[:2], ['cosign', 'verify-blob'])
            self.assertEqual(cmd[cmd.index('--certificate-github-workflow-sha') + 1], self.sha)
            self.verified.append('cosign')

    def test_all_assets_and_signature_checked(self):
        release.verify_published(self.tag)
        expected = [(name, predicate) for name in self.packages
                    for predicate in ("https://slsa.dev/provenance/v1", "https://spdx.dev/Document/v2.3")]
        self.assertCountEqual(self.verified, [*self.files, "cosign", *expected])

    def test_reject_invalid_publication_before_download(self):
        with patch.object(release.subprocess, 'run') as run:
            with self.assertRaises(ValueError):
                release.verify_published('--latest')
            for change in (dict(immutable=False), dict(target_commitish='master'), dict(prerelease=False),
                           dict(assets=self.metadata['assets'] * 2)):
                with patch.dict(self.metadata, change), self.assertRaises(ValueError):
                    release.verify_published(self.tag)
            run.assert_not_called()

    def test_mismatch_with_signed_manifest(self):
        self.files[self.packages[0]] = b'modified'
        with self.assertRaises(ValueError):
            release.verify_published(self.tag)
