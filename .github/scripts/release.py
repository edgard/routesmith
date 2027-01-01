"""Prepare a desktop draft or verify a published release (Python 3.11+)."""

from hashlib import sha256
from http.client import HTTPSConnection
from io import BytesIO
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib
from zipfile import ZipFile

REPO = 'edgard/routesmith'
REF = 'refs/heads/master'
TARGETS = ('arm64.zip', 'x86_64.zip', 'x64-setup.exe', 'amd64.deb')


def api(endpoint, *args, **kwargs):
    return subprocess.check_output(['gh', 'api', f'repos/{REPO}/{endpoint}', *args], **kwargs)


def pages(endpoint):
    for page in json.loads(api(endpoint, '--paginate', '--slurp')):
        yield from page


def check_available(tag):
    # The read-only preflight sees published releases. The draft job also sees drafts.
    if any(item['name'] == tag for item in pages('tags?per_page=100')):
        raise ValueError(f'Tag {tag} already exists')
    if any(item['tag_name'] == tag for item in pages('releases?per_page=100')):
        raise ValueError(f'Release or draft {tag} already exists')


def check_source():
    if (os.environ['GITHUB_REPOSITORY'] != REPO or os.environ['GITHUB_REF'] != REF
            or os.environ['GITHUB_EVENT_NAME'] != 'workflow_dispatch'):
        raise ValueError('Run Release desktop manually on upstream master')


def preflight():
    check_source()
    version = tomllib.loads(Path('Cargo.toml').read_text())['workspace']['package']['version']
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:-rc\.[0-9]+)?', version):
        raise ValueError('Unsupported desktop version')
    tag = 'v' + version
    notes = Path(f'docs/releases/{tag}.md')
    if not notes.is_file() or not notes.read_text().strip():
        raise ValueError(f'Missing or empty {notes}')
    if not Path('Cargo.lock').is_file():
        raise ValueError('Commit Cargo.lock alongside Cargo.toml')
    check_available(tag)
    subprocess.run(['cargo', 'metadata', '--locked', '--format-version', '1'],
                   stdout=subprocess.DEVNULL, check=True)
    with open(os.environ['GITHUB_OUTPUT'], 'a') as output:
        print(f'version={version}', file=output)


def collect(version, directory):
    """Use only this run's uploads. Re-running a target replaces its own upload."""
    run = int(os.environ['GITHUB_RUN_ID'])
    commit = os.environ['GITHUB_SHA']
    prefix = f'installer-{run}-{commit}-'
    listing = api(f'actions/runs/{run}/artifacts?per_page=100', '--paginate', '--slurp')
    artifacts = [a for page in json.loads(listing) for a in page['artifacts']]
    packages = []
    for target in TARGETS:
        matches = [a for a in artifacts if a['name'] == prefix + target]
        if len(matches) != 1:
            raise ValueError(f'Expected one {target} artifact; found {len(matches)}. Rerun that target.')
        item = matches[0]
        source = item['workflow_run']
        if item['expired'] or source['id'] != run or source['head_sha'] != commit:
            raise ValueError(f'Expired or unrelated upload; rerun {target}')
        data = api(f"actions/artifacts/{item['id']}/zip")
        if item['digest'] != 'sha256:' + sha256(data).hexdigest():
            raise ValueError(f'Artifact digest mismatch: {target}')
        path = directory / f'Routesmith_{version}_{target}'
        with ZipFile(BytesIO(data)) as archive:
            if archive.namelist() != [path.name]:
                raise ValueError(f'Unexpected files in {target}')
            entry = archive.getinfo(path.name)
            if not entry.file_size or stat.S_IFMT(entry.external_attr >> 16) not in (0, stat.S_IFREG):
                raise ValueError(f'Expected a regular installer for {target}')
            path.write_bytes(archive.read(entry))
        packages.append(path)
    if len(artifacts) != len(packages):
        raise ValueError('Unexpected additional release artifact')
    return packages


def checksums(packages):
    return ''.join(f'{sha256(p.read_bytes()).hexdigest()}  {p.name}\n' for p in packages)


def verify_signature(directory, commit):
    subprocess.run(['cosign', 'verify-blob', '--bundle', directory / 'SHA256SUMS.sigstore.json',
                    '--certificate-identity', f'https://github.com/{REPO}/.github/workflows/release.yml@{REF}',
                    '--certificate-oidc-issuer', 'https://token.actions.githubusercontent.com',
                    '--certificate-github-workflow-sha', commit, directory / 'SHA256SUMS'], check=True)


def sign(packages, directory):
    manifest = directory / 'SHA256SUMS'
    bundle = directory / 'SHA256SUMS.sigstore.json'
    manifest.write_text(checksums(packages))
    subprocess.run(['cosign', 'sign-blob', '--yes', '--bundle', bundle, manifest], check=True)
    verify_signature(directory, os.environ['GITHUB_SHA'])
    return [*packages, manifest, bundle]


def verify_published(tag):
    """Check all six public assets without draft or publication permissions."""
    if not re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+(?:-rc\.[0-9]+)?', tag):
        raise ValueError('Unsupported desktop tag')
    release = json.loads(api(f'releases/tags/{tag}'))
    commit = json.loads(api(f'commits/{tag}'))['sha']
    if (not re.fullmatch(r'[0-9a-f]{40}', commit) or release['draft'] or not release['immutable']
            or release['tag_name'] != tag or release['target_commitish'] != commit
            or release['prerelease'] != ('-rc.' in tag)):
        raise ValueError('Expected an immutable release at the tagged commit')
    installers = [f'Routesmith_{tag[1:]}_{target}' for target in TARGETS]
    names = [*installers, 'SHA256SUMS', 'SHA256SUMS.sigstore.json']
    if (sorted(a['name'] for a in release['assets']) != sorted(names)
            or any(a['state'] != 'uploaded' for a in release['assets'])):
        raise ValueError('Unexpected published assets')
    with TemporaryDirectory() as work:
        directory = Path(work)
        subprocess.run(['gh', 'release', 'download', tag, '-R', REPO, '--dir', work], check=True)
        for name in names:
            subprocess.run(['gh', 'release', 'verify-asset', tag, directory / name, '-R', REPO], check=True)
        verify_signature(directory, commit)
        expected = checksums(directory / name for name in installers)
        if (directory / 'SHA256SUMS').read_bytes() != expected.encode():
            raise ValueError('Published installers differ from signed checksums')
        for name in installers:
            for predicate in ("https://slsa.dev/provenance/v1", "https://spdx.dev/Document/v2.3"):
                subprocess.run([
                    "gh", "attestation", "verify", directory / name, "--repo", REPO,
                    "--cert-identity", f"https://github.com/{REPO}/.github/workflows/release.yml@{REF}",
                    "--source-digest", commit, "--predicate-type", predicate,
                ], check=True)
    print(f'Verified {REPO} {tag} at {commit} ({len(names)} assets)')


def create_draft(tag):
    commit = os.environ['GITHUB_SHA']
    notes = api(f'contents/docs/releases/{tag}.md?ref={commit}',
                '-H', 'Accept: application/vnd.github.raw+json').decode()
    if not notes.strip():
        raise ValueError(f'Empty release notes for {tag}')
    metadata = dict(tag_name=tag, target_commitish=commit, name=f'Routesmith {tag}',
                    body=notes.replace('](../', f'](https://github.com/{REPO}/blob/{commit}/docs/'),
                    prerelease='-rc.' in tag, draft=True)
    check_available(tag)
    return json.loads(api('releases', '-X', 'POST', '--input', '-', input=json.dumps(metadata).encode()))


def upload(release_id, path):
    # Upload by ID: the tag does not exist until the maintainer publishes.
    client = HTTPSConnection('uploads.github.com', timeout=120)
    try:
        client.request('POST', f'/repos/{REPO}/releases/{release_id}/assets?name={path.name}',
                       body=path.read_bytes(), headers={
                           'User-Agent': 'routesmith-release',
                           'Authorization': 'Bearer ' + os.environ['GH_TOKEN'],
                           'Content-Type': 'application/octet-stream',
                       })
        response = client.getresponse()
        if response.status != 201:
            raise ValueError(f'Upload failed for {path.name}: HTTP {response.status}')
    finally:
        client.close()


def verify_draft(release_id, tag, files):
    result = json.loads(api(f'releases/{release_id}'))
    if (result['id'] != release_id or not result['draft'] or result['tag_name'] != tag
            or result['target_commitish'] != os.environ['GITHUB_SHA']
            or result['prerelease'] != ('-rc.' in tag)):
        raise ValueError('Draft metadata does not match the dispatched release')
    expected = {p.name: p for p in files}
    for asset in result['assets']:
        path = expected.pop(asset['name'], None)
        if not path or asset['state'] != 'uploaded':
            raise ValueError('Unexpected, duplicate or incomplete draft asset')
        data = api(f"releases/assets/{asset['id']}", '-H', 'Accept: application/octet-stream')
        if data != path.read_bytes():
            raise ValueError(f'Draft readback mismatch for {path.name}')
    if expected:
        raise ValueError(f'Missing assets: {sorted(expected)}')


def prepare():
    """Validate all uploads before passing their digests to the attestation action."""
    check_source()
    version = os.environ['VERSION']
    check_available('v' + version)
    directory = Path('dist')
    directory.mkdir()
    packages = collect(version, directory)
    (directory / 'SHA256SUMS').write_text(checksums(packages))


def draft():
    check_source()
    version = os.environ['VERSION']
    tag = 'v' + version
    check_available(tag)
    directory = Path('dist')
    packages = [directory / f'Routesmith_{version}_{target}' for target in TARGETS]
    if (directory / 'SHA256SUMS').read_bytes() != checksums(packages).encode():
        raise ValueError('Installers differ from the attested checksums')
    files = sign(packages, directory)
    created = create_draft(tag)
    with open(os.environ['GITHUB_STEP_SUMMARY'], 'a') as summary:
        link = created['html_url']
        print(f'Draft {created["id"]}: {link}', flush=True)
        try:
            for path in files:
                upload(created['id'], path)
            verify_draft(created['id'], tag, files)
        except Exception:
            print(f'**Do not publish.** Inspect and discard [incomplete {tag}]({link}) before retrying.',
                  file=summary)
            raise
        print(f'Review [verified draft {tag}]({link}) (ID {created["id"]}) '
              f'for commit `{os.environ["GITHUB_SHA"]}`. Publish manually after review.', file=summary)


if __name__ == '__main__':
    if sys.argv[1:] == ['preflight']:
        preflight()
    elif sys.argv[1:] == ['prepare']:
        prepare()
    elif sys.argv[1:] == ['draft']:
        draft()
    elif len(sys.argv) == 3 and sys.argv[1] == 'verify':
        verify_published(sys.argv[2])
    else:
        sys.exit('Expected preflight, prepare, draft or verify TAG')
