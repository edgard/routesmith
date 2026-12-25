## ADDED Requirements

### Requirement: Accurate provider and price disclosures
Update and daily confirmation SHALL identify all distinct configured AI models that may receive requests and describe geocoding according to the actual mode, scope and sharing permissions. Settings and results MUST explicitly identify unavailable estimates when prices or usage are missing.

#### Scenario: Separate analyst and missing prices
- **WHEN** titles may use a separate analyst and editor and the rider leaves one required rate blank
- **THEN** confirmation identifies both models and possible charges, pricing help does not promise automatic default prices and a run using both models shows an unavailable estimate in its result and History

#### Scenario: Public geocoder cannot be used
- **WHEN** public Nominatim is configured for a daily run, automatic Update or manual review of more than five selected routes
- **THEN** disclosure does not say precise coordinates will be sent there and the run sends none to that service

#### Scenario: Free, incomplete and uncertain estimates
- **WHEN** usage is complete and every applicable input and output rate is explicitly zero
- **THEN** the estimate is zero, unlike missing usage, an uncertain request or an absent required rate, which make the overall estimate unavailable
- **AND** known subtotals are labeled partial and never presented as the full charge; unused models do not affect the estimate

### Requirement: Home centre exclusion by geographic position
The app SHALL exclude every precise geocoding candidate within 0.00001° inclusive on both latitude and shortest wrapped longitude of home. At either exact pole longitude MUST be ignored when comparing a point at that pole. The exclusion applies before request construction even with private sharing enabled and is independent of the Near home search radius.

#### Scenario: Equivalent longitude
- **WHEN** a selected route contains a geocoding candidate at longitude −180° at the same latitude as home at +180°, or both points are at the same pole
- **THEN** no request shares that home position and unrelated eligible points retain their existing policy

#### Scenario: Exclusion boundary
- **WHEN** otherwise eligible points differ from home by exactly 0.00001° on both axes or by 0.00002° on one axis away from the poles
- **THEN** the first is excluded and the second remains subject to ordinary sharing rules

### Requirement: Current download accounting
Settings SHALL include street map cache changes in all-account disk usage without requiring a route refresh. A clear confirmation MUST be renewed if the displayed byte total changes before deletion.

#### Scenario: Tiles arrive after opening the library
- **WHEN** viewing a map adds cached tiles without changing routes and the rider opens Library & data
- **THEN** the total includes the new files, the confirmation names street maps and a cache change before submission prevents deletion until the updated total is reviewed

#### Scenario: Cache contention or partial failure
- **WHEN** exclusive clearing cannot start before the lock timeout
- **THEN** no files are removed, the rider receives a retryable busy result and a late worker cannot execute that confirmation
- **AND** if deletion instead starts but fails partway, Settings reports incomplete clearing and recomputes remaining bytes rather than claiming success

### Requirement: Device-specific instructions
Sign-out and daily scheduling SHALL identify the actual platform or use platform-neutral device language.

#### Scenario: Windows and Linux user
- **WHEN** a rider inspects, disables or confirms a schedule or signs out on Windows or Linux
- **THEN** the UI never identifies that device as a Mac
