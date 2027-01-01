# Desktop workspace

## MODIFIED Requirements

### Requirement: Native release qualification
Native releases SHALL require verified installers and manual publication of the reviewed draft, not a local assessment, source-bound evidence or a minimum runtime score. Mac releases SHALL use ad hoc app and worker signatures and a Sigstore-signed SHA-256 manifest. They MUST NOT require an Apple developer account, Developer ID, notarization or stapling.

#### Scenario: Evaluate a native candidate
- **WHEN** a maintainer checks a native build on the local Apple silicon Mac
- **THEN** local checks remain available for the six capabilities, profile continuity, interrupted recovery and upgrades, including restricted credentials without assuming continued Keychain access
- **AND** performance and memory measurement is optional and its results do not authorize or block packaging or release
- **AND** the extracted app and worker pass signature and integrity checks, and release instructions explain how to verify the download, handle a macOS first-open warning for this app and reauthorize credentials if needed

#### Scenario: Withhold an unqualified release
- **WHEN** a required installer check fails, the release files differ from the checked packages or the signed manifest cannot be verified
- **THEN** the release remains unpublished and the failed check is reported

#### Scenario: Prepare a release without migration evidence
- **WHEN** the workspace version changes and the local assessment is absent, stale or below the former 80-point threshold
- **THEN** local packaging and preparation of a verified release draft do not require new measurements, a weighted score or a committed evidence update
- **AND** passing local checks alone never replaces installer verification or manual publication
