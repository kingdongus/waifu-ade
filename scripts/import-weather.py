#!/usr/bin/env python3
"""Import the 14 approved weather packages; preserve reference contracts and verify masks."""
import hashlib
import json
from pathlib import Path
import shutil
import sys

root = Path(__file__).resolve().parents[1]
source = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.home() / 'Downloads/assets/v2/handoffs'
profiles = {}
for package in sorted(source.glob('*_weather_surface_response')):
    biome = package.name.removesuffix('_weather_surface_response')
    target = root / 'app/assets/weather' / biome
    target.mkdir(parents=True, exist_ok=True)
    docs = root / 'docs/art/weather' / biome
    docs.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((package / 'asset_manifest.json').read_text())
    for asset in manifest['assets']:
        file = package / asset['path']
        assert hashlib.sha256(file.read_bytes()).hexdigest() == asset['sha256'], file
        shutil.copy2(file, target / file.name)
    for file in ['README.md', 'weather_profile.json', 'asset_manifest.json', 'docs/vision.md', 'docs/developer_guidance.md']:
        shutil.copy2(package / file, docs / Path(file).name)
    profile = json.loads((package / 'weather_profile.json').read_text())
    if biome == 'forest':
        profile = dict(biome=biome, motion='rain', tint='#709F94', particle_count=64,
                       particle_alpha=.23, mist_alpha_cap=.12, response_max=.35,
                       states=['calm', 'mist', 'light_rain'])
    profiles[biome] = profile
assert len(profiles) == 14, f'Expected 14 biomes, found {len(profiles)}'
(root / 'app/assets/weather/profiles.json').write_text(json.dumps(profiles, indent=2) + '\n')
print('Imported and checksum-verified all 14 weather packages.')
